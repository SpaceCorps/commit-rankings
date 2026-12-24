//! Collects, judges and exports against stand-ins for GitHub and the model.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use rankings_collector::Collector;
use rankings_graphql::Client;
use rankings_llm::Llm;
use rankings_refresh::judging::{Judge, Waiting};
use rankings_store::Store;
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

fn github(searches: Arc<AtomicUsize>) -> Router {
    Router::new().route(
        "/graphql",
        post(move |Json(request): Json<Value>| async move { reply(&request, &searches) }),
    )
}

fn reply(request: &Value, searches: &AtomicUsize) -> Response {
    let query = request["query"].as_str().unwrap();
    let variables = &request["variables"];
    let timeout = || (StatusCode::BAD_GATEWAY, "<html>timeout</html>").into_response();
    let data = |data: Value| Json(json!({ "data": data })).into_response();
    if query.contains("commitContributionsByRepository") {
        let login = variables["login"].as_str().unwrap();
        // Huge's commits are all in a data dump, the others' in an app.
        let repo = if login == "Huge" {
            "Huge/dump"
        } else {
            "x/app"
        };
        return data(json!({
            "user": { "id": "U1", "contributionsCollection": {
                "commitContributionsByRepository": [
                    { "repository": { "nameWithOwner": repo, "isPrivate": false },
                      "contributions": { "totalCount": 50 } },
                    { "repository": { "nameWithOwner": "x/secret", "isPrivate": true },
                      "contributions": { "totalCount": 9 } },
                ] } },
            "search": { "issueCount": 0, "nodes": [] },
        }));
    }
    if query.contains("history(") {
        assert_ne!(
            variables["name"], "secret",
            "private repositories are never read"
        );
        let message = if variables["name"] == "dump" {
            "data update 17"
        } else {
            "add dark mode"
        };
        return data(json!({ "repository": { "defaultBranchRef": { "target": {
            "p0": { "nodes": [{ "messageHeadline": message, "additions": 3,
                                "deletions": 0, "changedFilesIfAvailable": 1 }] },
        } } } }));
    }
    if query.contains("... on Issue") {
        return data(json!({ "search": { "nodes": [
            { "title": "Recheck: please", "createdAt": "2999-01-01T00:00:00Z",
              "author": { "login": "Steady" } },
            { "title": "Recheck: not listed", "createdAt": "2999-01-01T00:00:00Z",
              "author": { "login": "stranger" } },
        ] } }));
    }
    if query.contains("search(type: USER") {
        if searches.fetch_add(1, Ordering::SeqCst) == 0 {
            let headers = [("retry-after", "1")];
            return (StatusCode::FORBIDDEN, headers, "secondary rate limit").into_response();
        }
        let nodes: Vec<Value> = USERS
            .iter()
            .map(|(login, followers, _)| {
                json!({ "login": login, "followers": { "totalCount": followers } })
            })
            .collect();
        return data(json!({ "search": {
            "userCount": 1234,
            "pageInfo": { "hasNextPage": false, "endCursor": null },
            "nodes": nodes,
        } }));
    }
    let login = variables["login"].as_str();
    let found = USERS.iter().find(|(name, ..)| Some(*name) == login);
    if query.contains("$from") {
        let (name, _, commits) = found.unwrap();
        if *name == "Huge" && variables["from"].is_null() {
            return timeout();
        }
        let share = if variables["from"].is_null() { 1 } else { 12 };
        return data(json!({ "user": { "contributionsCollection": counts(commits / share) } }));
    }
    if login.is_some() {
        let user = found
            .filter(|(name, ..)| *name != "gone")
            .map(|(name, followers, _)| profile(name, *followers));
        return data(json!({ "user": user }));
    }
    timeout() // every batch fails, so users are loaded one at a time
}

/// Calls "data update" automated and "add dark mode" a feature.
fn model() -> Router {
    Router::new().route(
        "/v1/chat/completions",
        post(
            |headers: HeaderMap, Json(request): Json<Value>| async move {
                assert_eq!(headers["authorization"], "Bearer key");
                assert_eq!(request["reasoning_effort"], "low");
                let asked = request["messages"][1]["content"].as_str().unwrap();
                let answer = if asked.contains("data update") {
                    r#"{"patterns":[{"kind":"data_dump","certainty":96,"commits":[0]}],"features":[]}"#
                } else {
                    r#"```json {"patterns":[],"features":[0]} ```"#
                };
                Json(json!({ "choices": [
                { "finish_reason": "stop", "message": { "content": answer } }
            ] }))
            },
        ),
    )
}

#[tokio::test]
async fn collects_judges_and_exports() {
    let api = listen(github(Arc::default())).await;
    let github =
        || Client::with_url("token".into(), format!("{api}/graphql"), Duration::ZERO).unwrap();
    let location = rankings_locations::find("sweden").unwrap();
    let snapshot = Collector::new(github())
        .collect(&location.query(), 1000)
        .await
        .unwrap();
    assert_eq!(snapshot.total_users, 1234);
    assert_eq!(snapshot.min_followers, 20);
    assert!(snapshot.unavailable.is_empty());
    // Huge's 600,000 is the sum of twelve months.
    let huge = snapshot.users.iter().find(|u| u.login == "Huge").unwrap();
    assert_eq!(huge.commits, 600_000);

    let dir = std::env::temp_dir().join(format!("pipeline-test-{}", std::process::id()));
    let store = Arc::new(Store::open(dir.join("data")).unwrap());
    store.put("sweden", snapshot).unwrap();

    let judge = Judge {
        store: store.clone(),
        github: github(),
        llm: Llm::new(&listen(model()).await, "key".into(), "cheap".into()).unwrap(),
        max_age: jiff::SignedDuration::from_hours(24),
        threshold: 80,
        requests: None,
    };
    let now = jiff::Timestamp::now();
    let logins = |queue: &[Waiting]| queue.iter().map(|w| w.login.clone()).collect::<Vec<_>>();
    let queue = judge.queue(now, &[]);
    assert_eq!(logins(&queue), ["Huge", "busy", "steady"]);
    for waiting in &queue {
        judge.one(waiting).await.unwrap();
    }
    assert!(judge.queue(jiff::Timestamp::now(), &[]).is_empty());

    // A listed developer who asks is judged again, but only once a month.
    let requests = rankings_rechecks::open(&github(), "o/r").await.unwrap();
    let queue = judge.queue(jiff::Timestamp::now(), &requests);
    assert_eq!(logins(&queue), ["steady"]);
    assert!(queue[0].requested);
    judge.one(&queue[0]).await.unwrap();
    assert!(judge.queue(jiff::Timestamp::now(), &requests).is_empty());

    // A second store reads what the first one saved.
    let store = Store::open(dir.join("data")).unwrap();
    let out = dir.join("export");
    rankings_export::export(&store, &out).unwrap();
    let read = |path: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(out.join(path)).unwrap()).unwrap()
    };
    let sweden = read("api/sweden.json");
    let real = &sweden["rankings"]["real"]["users"];
    // All of Huge's commits are automated: last, but still listed.
    assert_eq!(real[0]["login"], "busy");
    assert_eq!(real[2]["login"], "Huge");
    assert_eq!(real[2]["real_commits"], 0);
    assert_eq!(real[2]["commits"], 600_000);
    assert_eq!(real[0]["features_shipped"], 1);
    assert_eq!(sweden["rankings"]["commits"]["users"][0]["login"], "Huge");
    assert_eq!(sweden["judged"], 3);
    assert_eq!(real[2]["patterns"][0]["kind"], "data_dump");
    assert_eq!(real[2]["patterns"][0]["certainty"], 96);
    let badge = std::fs::read_to_string(out.join("badge/sweden/commits/huge.svg")).unwrap();
    assert!(badge.contains("#1 Sweden"));
    assert_eq!(real[0]["worldwide_rank"], 1);
    // With only Sweden collected, worldwide is built from it.
    let worldwide = read("api/worldwide.json");
    assert_eq!(worldwide["considered"], 3);
    let index = read("api/locations.json");
    assert!(index.as_array().unwrap().len() > 100);

    std::fs::remove_dir_all(dir).unwrap();
}
