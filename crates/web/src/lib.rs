//! The HTTP routes.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{Html as HtmlBody, IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Json, Router};
use maud::Html;
use serde_json::json;

use rankings_badge as badge;
use rankings_locations::{self as locations, Location};
use rankings_pages::{self as pages, Site};
use rankings_ranking::{LISTED, Metric};
use rankings_store::Store;

pub struct App {
    pub site: Site,
    pub store: Arc<Store>,
    pub consider: usize,
}

type Shared = State<Arc<App>>;

const CACHE: (HeaderName, &str) = (header::CACHE_CONTROL, "public, max-age=600");

pub fn router(app: App) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/faq", get(faq))
        .route("/{slug}", get(commits))
        .route("/{slug}/{metric}", get(by_metric))
        .route("/api/{file}", get(api))
        .route("/badge/{slug}/{metric}/{login}", get(badge))
        .route("/style.css", get(style))
        .route("/favicon.svg", get(favicon))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/healthz", get(|| async { "ok" }))
        .fallback(missing)
        .with_state(Arc::new(app))
}

fn cached(page: Html) -> Response {
    ([CACHE], HtmlBody(page.into_string())).into_response()
}

fn not_found(app: &App) -> Response {
    let page = pages::not_found(&app.site).into_string();
    (StatusCode::NOT_FOUND, HtmlBody(page)).into_response()
}

async fn missing(State(app): Shared) -> Response {
    not_found(&app)
}

async fn home(State(app): Shared) -> Response {
    let leader = |slug: &str| {
        let board = app.store.get(slug)?;
        let top = board.ranked(Metric::Commits).next()?;
        Some(top.login.clone())
    };
    cached(pages::home(&app.site, leader))
}

async fn faq(State(app): Shared) -> Response {
    cached(pages::faq(&app.site, app.consider))
}

async fn commits(State(app): Shared, Path(slug): Path<String>) -> Response {
    ranking(&app, &slug, Metric::Commits)
}

async fn by_metric(State(app): Shared, Path((slug, metric)): Path<(String, String)>) -> Response {
    match Metric::from_key(&metric) {
        // The commits ranking lives at the location's own address.
        Some(Metric::Commits) => match locations::find(&slug) {
            Some(l) => {
                Redirect::permanent(&pages::location_path(l, Metric::Commits)).into_response()
            }
            None => not_found(&app),
        },
        Some(metric) => ranking(&app, &slug, metric),
        None => not_found(&app),
    }
}

fn ranking(app: &App, slug: &str, metric: Metric) -> Response {
    let Some(location) = locations::find(slug) else {
        return not_found(app);
    };
    match app.store.get(slug) {
        Some(board) => cached(pages::location(&app.site, location, &board, metric)),
        None => pending(app, location),
    }
}

fn pending(app: &App, location: &Location) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::RETRY_AFTER, "3600")],
        HtmlBody(pages::pending(&app.site, location).into_string()),
    )
        .into_response()
}

async fn api(State(app): Shared, Path(file): Path<String>) -> Response {
    let Some(location) = file.strip_suffix(".json").and_then(locations::find) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))).into_response();
    };
    let Some(board) = app.store.get(&location.slug) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "still being collected" })),
        )
            .into_response();
    };
    let data = &board.snapshot;
    let mut body = json!({
        "location": location.slug,
        "title": location.title,
        "generated": data.generated,
        "total_users": data.total_users,
        "min_followers": data.min_followers,
        "unavailable": data.unavailable,
        "rankings": {},
    });
    for metric in Metric::ALL {
        let users: Vec<_> = board
            .ranked(metric)
            .take(LISTED)
            .enumerate()
            .map(|(i, u)| json!({ "rank": i + 1, "login": u.login, "count": metric.count(u) }))
            .collect();
        body["rankings"][metric.key()] =
            json!({ "users": users, "organizations": board.orgs(metric) });
    }
    (
        [CACHE, (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
        Json(body),
    )
        .into_response()
}

/// `…/USERNAME.svg` is the badge, and `…/USERNAME` leads to that user's row.
async fn badge(
    State(app): Shared,
    Path((slug, metric, login)): Path<(String, String, String)>,
) -> Response {
    let (Some(location), Some(metric)) = (locations::find(&slug), Metric::from_key(&metric)) else {
        return not_found(&app);
    };
    let board = app.store.get(&slug);
    let (login, image) = match login.strip_suffix(".svg") {
        Some(login) => (login, true),
        None => (login.as_str(), false),
    };
    let rank = board.as_ref().and_then(|b| b.rank_of(metric, login));
    if image {
        let label = format!("GitHub {}", metric.label().to_lowercase());
        let svg = badge::render(&label, &location.title, rank).into_string();
        return ([CACHE, (header::CONTENT_TYPE, "image/svg+xml")], svg).into_response();
    }
    let mut target = pages::location_path(location, metric);
    // Use the login as GitHub spells it: ids are case-sensitive.
    if let Some(user) = board
        .as_ref()
        .and_then(|b| b.ranked(metric).take(LISTED).nth(rank? - 1))
    {
        target.push_str(&format!("#{}", pages::row_id(&user.login)));
    }
    Redirect::temporary(&target).into_response()
}

async fn style() -> Response {
    let css = pages::STYLE;
    (
        [CACHE, (header::CONTENT_TYPE, "text/css; charset=utf-8")],
        css,
    )
        .into_response()
}

async fn favicon() -> Response {
    let svg = pages::FAVICON;
    ([CACHE, (header::CONTENT_TYPE, "image/svg+xml")], svg).into_response()
}

async fn robots(State(app): Shared) -> String {
    format!(
        "User-agent: *\nAllow: /\nSitemap: {}/sitemap.xml\n",
        app.site.url
    )
}

async fn sitemap(State(app): Shared) -> Response {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    let url = &app.site.url;
    for path in ["/", "/faq"] {
        xml.push_str(&format!("<url><loc>{url}{path}</loc></url>\n"));
    }
    for location in locations::all() {
        let Some(board) = app.store.get(&location.slug) else {
            continue;
        };
        let updated = board.snapshot.generated.strftime("%Y-%m-%d");
        for metric in Metric::ALL {
            let path = pages::location_path(location, metric);
            xml.push_str(&format!(
                "<url><loc>{url}{path}</loc><lastmod>{updated}</lastmod></url>\n"
            ));
        }
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml")], xml).into_response()
}
