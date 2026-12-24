//! Collects from a stand-in for GitHub's API, then reads the pages it produces.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use rankings_collector::Collector;
use rankings_graphql::Client;
use rankings_pages::Site;
use rankings_ranking::{Board, Metric};
use rankings_store::Store;
use rankings_web as web;
use serde_json::{Value, json};

async fn listen(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}

/// Followers, and then commits, of each user the stand-in knows.
const USERS: [(&str, u64, u64); 4] = [
    ("steady", 900, 2_000),
    ("Huge", 40, 600_000), // a year is too much for one query
    ("busy", 30, 30_000),
    ("gone", 20, 1), // deleted after the search
];

fn profile(login: &str, followers: u64) -> Value {
    json!({
        "login": login,
        "name": format!("<{login}>"),
        "avatarUrl": "https://avatars.githubusercontent.com/u/1?v=4",
        "followers": { "totalCount": followers },
        "organizations": { "nodes": [{ "login": "Acme" }] },
    })
}

fn counts(commits: u64) -> Value {
    json!({
        "totalCommitContributions": commits,
        "restrictedContributionsCount": 1,
        "contributionCalendar": { "totalContributions": commits + 2 },
    })
}

fn github(rate_limited: Arc<AtomicUsize>) -> Router {
    Router::new().route(
        "/graphql",
        post(move |Json(request): Json<Value>| async move { reply(&request, &rate_limited) }),
    )
}

fn reply(request: &Value, rate_limited: &AtomicUsize) -> Response {
    let query = request["query"].as_str().unwrap();
    let variables = &request["variables"];
    let timeout = || (StatusCode::BAD_GATEWAY, "<html>timeout</html>").into_response();
    if query.contains("search(type: USER") {
        if rate_limited.fetch_add(1, Ordering::SeqCst) == 0 {
            return (
                StatusCode::FORBIDDEN,
                [("retry-after", "1")],
                "secondary rate limit",
            )
                .into_response();
        }
        let nodes: Vec<Value> = USERS
            .iter()
            .map(|(login, followers, _)| {
                json!({ "login": login, "followers": { "totalCount": followers } })
            })
            .collect();
        return Json(json!({ "data": { "search": {
            "userCount": 1234,
            "pageInfo": { "hasNextPage": false, "endCursor": null },
            "nodes": nodes,
        } } }))
        .into_response();
    }
    let login = variables["login"].as_str();
    let found = USERS.iter().find(|(name, ..)| Some(*name) == login);
    if query.contains("$from") {
        let (name, _, commits) = found.unwrap();
        if *name == "Huge" && variables["from"].is_null() {
            return timeout();
        }
        let share = if variables["from"].is_null() { 1 } else { 12 };
        return Json(json!({ "data": { "user": {
            "contributionsCollection": counts(commits / share),
        } } }))
        .into_response();
    }
    if login.is_some() {
        let user = found
            .filter(|(name, ..)| *name != "gone")
            .map(|(name, followers, _)| profile(name, *followers));
        return Json(json!({ "data": { "user": user } })).into_response();
    }
    timeout() // every batch fails, so users are loaded one at a time
}

#[tokio::test]
async fn heaviest_users_are_collected_and_ranked_first() {
    let api = listen(github(Arc::default())).await;
    let client =
        Client::with_url("token".into(), format!("{api}/graphql"), Duration::ZERO).unwrap();
    let location = rankings_locations::find("sweden").unwrap();
    let snapshot = Collector::new(client)
        .collect(&location.query(), 1000)
        .await
        .unwrap();

    assert_eq!(snapshot.total_users, 1234);
    assert_eq!(snapshot.min_followers, 20);
    assert!(snapshot.unavailable.is_empty());
    let board = Board::new(snapshot.clone());
    let ranked: Vec<_> = board
        .ranked(Metric::Commits)
        .map(|u| (u.login.as_str(), u.commits))
        .collect();
    // Huge's 600,000 is the sum of twelve months.
    assert_eq!(
        ranked,
        [("Huge", 600_000), ("busy", 30_000), ("steady", 2_000)]
    );

    let dir = std::env::temp_dir().join(format!("site-test-{}", std::process::id()));
    let store = Arc::new(Store::open(dir.clone()).unwrap());
    store.put("sweden", snapshot).unwrap();
    // A second store reads what the first one saved.
    let store = Arc::new(Store::open(dir.clone()).unwrap());
    let site = listen(web::router(web::App {
        site: Site {
            name: "Test".into(),
            url: "https://example.test".into(),
            source: None,
            contact: None,
        },
        store,
        consider: 1000,
    }))
    .await;

    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let get = async |path: &str| http.get(format!("{site}{path}")).send().await.unwrap();

    let page = get("/sweden").await.text().await.unwrap();
    assert!(page.find("u-Huge").unwrap() < page.find("u-busy").unwrap());
    assert!(page.contains("600,000"));
    assert!(page.contains("&lt;Huge&gt;") && !page.contains("<Huge>"));

    let api: Value = get("/api/sweden.json").await.json().await.unwrap();
    assert_eq!(api["rankings"]["commits"]["users"][0]["login"], "Huge");

    let badge = get("/badge/sweden/commits/huge.svg").await;
    assert_eq!(badge.headers()["content-type"], "image/svg+xml");
    assert!(badge.text().await.unwrap().contains("#1 Sweden"));
    let link = get("/badge/sweden/commits/huge").await;
    assert_eq!(link.headers()["location"], "/sweden#u-Huge");

    assert_eq!(get("/sweden/public").await.status(), 200);
    assert_eq!(
        get("/sweden/commits").await.headers()["location"],
        "/sweden"
    );
    assert_eq!(get("/norway").await.status(), 503);
    assert_eq!(get("/atlantis").await.status(), 404);
    assert_eq!(get("/sweden/atlantis").await.status(), 404);
    assert!(
        get("/sitemap.xml")
            .await
            .text()
            .await
            .unwrap()
            .contains("/sweden/all")
    );
    assert_eq!(get("/").await.status(), 200);
    assert_eq!(get("/faq").await.status(), 200);

    std::fs::remove_dir_all(dir).unwrap();
}
