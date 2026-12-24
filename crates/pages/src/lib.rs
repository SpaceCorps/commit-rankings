//! The site's HTML.

use maud::{DOCTYPE, Html, html};

use rankings_locations::{self as locations, Location};
use rankings_ranking::{Board, LISTED, Metric};

/// The stylesheet the pages link to as `/style.css`.
pub const STYLE: &str = include_str!("../assets/style.css");
/// The icon the pages link to as `/favicon.svg`.
pub const FAVICON: &str = include_str!("../assets/favicon.svg");

pub struct Site {
    pub name: String,
    /// Where the site is reachable, without a trailing slash.
    pub url: String,
    /// The source repository, linked from the footer when it's public.
    pub source: Option<String>,
    /// Where to ask to be removed, as an email address.
    pub contact: Option<String>,
}

pub fn location_path(location: &Location, metric: Metric) -> String {
    match metric {
        Metric::Commits => format!("/{}", location.slug),
        _ => format!("/{}/{}", location.slug, metric.key()),
    }
}

/// The id of a user's table row. The prefix keeps logins apart from other ids.
pub fn row_id(login: &str) -> String {
    format!("u-{login}")
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

struct Meta<'a> {
    title: &'a str,
    description: &'a str,
    /// The canonical path, or None for a page search engines shouldn't list.
    path: Option<&'a str>,
}

fn page(site: &Site, meta: Meta, content: Html) -> Html {
    let title = if meta.path == Some("/") {
        format!("{} · {}", site.name, meta.title)
    } else {
        format!("{} · {}", meta.title, site.name)
    };
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (title) }
                meta name="description" content=(meta.description);
                @if let Some(path) = meta.path {
                    link rel="canonical" href={ (site.url) (path) };
                    meta property="og:url" content={ (site.url) (path) };
                } @else {
                    meta name="robots" content="noindex";
                }
                meta property="og:site_name" content=(site.name);
                meta property="og:type" content="website";
                meta property="og:title" content=(title);
                meta property="og:description" content=(meta.description);
                meta name="twitter:card" content="summary";
                link rel="icon" href="/favicon.svg" type="image/svg+xml";
                link rel="stylesheet" href="/style.css";
            }
            body {
                header.site {
                    a.brand href="/" { (site.name) }
                    nav {
                        a href="/worldwide" { "Worldwide" }
                        a href="/faq" { "FAQ" }
                    }
                }
                main { (content) }
                footer {
                    p {
                        "Counts come from GitHub's public API. Not affiliated with GitHub. "
                        "Inspired by " a href="https://committers.top" { "committers.top" } "."
                        @if let Some(source) = &site.source {
                            " " a href=(source) { "Source code" } "."
                        }
                    }
                }
            }
        }
    }
}

/// `leader` names the top committer of a location, if it has been collected.
pub fn home(site: &Site, leader: impl Fn(&str) -> Option<String>) -> Html {
    let mut places: Vec<&Location> = locations::all()
        .iter()
        .filter(|l| l.slug != "worldwide")
        .collect();
    places.sort_by_key(|l| l.title.to_lowercase());
    page(
        site,
        Meta {
            title: "Most active GitHub users by country",
            description: "GitHub users in each country ranked by their commits over the last \
                          year, with no upper limit and nobody removed for committing too much.",
            path: Some("/"),
        },
        html! {
            h1 { "Who commits the most on GitHub?" }
            p.lead {
                "GitHub users ranked by their commits over the last year. There is no upper "
                "limit, so nobody is removed for committing too much."
            }
            p { a.button href="/worldwide" { "See the worldwide ranking" } }
            div.find {
                label for="filter" { "Find a country or region" }
                input #filter type="search" autocomplete="off";
            }
            ul #places {
                @for l in &places {
                    li {
                        a href=(location_path(l, Metric::Commits)) { (l.title) }
                        @if let Some(top) = leader(&l.slug) {
                            span { (top) }
                        }
                    }
                }
            }
            p #none hidden { "No country or region matches." }
            script { (Html::from_already_escaped_const(FILTER_JS)) }
        },
    )
}

const FILTER_JS: &str = "
const input = document.getElementById('filter');
const items = [...document.querySelectorAll('#places li')];
const plain = s => s.normalize('NFD').replace(/\\p{M}/gu, '').toLowerCase();
input.addEventListener('input', () => {
  const wanted = plain(input.value.trim());
  let shown = 0;
  for (const item of items) {
    item.hidden = !plain(item.firstElementChild.textContent).includes(wanted);
    if (!item.hidden) shown++;
  }
  document.getElementById('none').hidden = shown > 0;
});
";

pub fn location(site: &Site, location: &Location, board: &Board, metric: Metric) -> Html {
    let data = &board.snapshot;
    let path = location_path(location, metric);
    let place = if location.slug == "worldwide" {
        "worldwide".to_string()
    } else {
        format!("in {}", location.title)
    };
    let heading = format!("Most active GitHub users {place}");
    let title = match metric {
        Metric::Commits => heading.clone(),
        _ => format!("{heading} by {}", metric.label().to_lowercase()),
    };
    let orgs = board.orgs(metric);
    let badge = format!("/badge/{}/{}", location.slug, metric.key());
    page(
        site,
        Meta {
            title: &title,
            description: &format!(
                "GitHub users {place} ranked by {} over the last year, with no upper limit.",
                metric.label().to_lowercase()
            ),
            path: Some(&path),
        },
        html! {
            h1 { (heading) }
            p.lead {
                @match metric {
                    Metric::Commits => "Ranked by commits to public repositories over the last year.",
                    Metric::Public => "Ranked by public contributions over the last year: commits, pull requests, issues and reviews.",
                    Metric::All => "Ranked by all contributions over the last year, including private ones for users who show them on their profile.",
                }
            }
            p.facts {
                "Counts the " (thousands((data.users.len() + data.unavailable.len()) as u64))
                " most-followed of " (thousands(data.total_users)) " users, which takes at least "
                (thousands(data.min_followers)) " followers. Updated "
                time datetime=(data.generated) { (data.generated.strftime("%-d %B %Y")) }
                ". " a href="/faq#missing" { "Not listed?" }
            }
            nav.tabs aria-label="Ranked by" {
                @for m in Metric::ALL {
                    a href=(location_path(location, m)) aria-current=[(m == metric).then_some("page")] {
                        (m.label())
                    }
                }
            }
            table.users {
                thead {
                    tr {
                        th.num { "Rank" }
                        th { "User" }
                        th.num.followers { "Followers" }
                        th.num { (metric.label()) }
                    }
                }
                tbody {
                    @for (i, user) in board.ranked(metric).take(LISTED).enumerate() {
                        tr id=(row_id(&user.login)) {
                            td.num.rank { (i + 1) }
                            td {
                                a.user href={ "https://github.com/" (user.login) } {
                                    img src={ (user.avatar_url) @if user.avatar_url.contains('?') { "&" } @else { "?" } "s=80" }
                                        width="40" height="40" alt="" loading="lazy";
                                    span {
                                        b { (user.login) }
                                        @if let Some(name) = &user.name { small { (name) } }
                                    }
                                }
                            }
                            td.num.followers { (thousands(user.followers)) }
                            td.num.count { (thousands(metric.count(user))) }
                        }
                    }
                }
            }
            @if !data.unavailable.is_empty() {
                p.facts {
                    "GitHub couldn't return counts for: "
                    @for (i, login) in data.unavailable.iter().enumerate() {
                        @if i > 0 { ", " }
                        a href={ "https://github.com/" (login) } { (login) }
                    }
                    "."
                }
            }
            @if !orgs.is_empty() {
                h2 { "Organizations" }
                p { "Organizations with the most public members among the users above." }
                table.orgs {
                    thead { tr { th.num { "Rank" } th { "Organization" } th.num { "Members" } } }
                    tbody {
                        @for (i, org) in orgs.iter().enumerate() {
                            tr {
                                td.num.rank { (i + 1) }
                                td { a href={ "https://github.com/" (org.login) } { (org.login) } }
                                td.num { (org.members) }
                            }
                        }
                    }
                }
            }
            h2 { "Add your rank to your profile" }
            p { "Put this in your README, with your GitHub login in place of USERNAME:" }
            pre { code {
                "[![My rank](" (site.url) (badge) "/USERNAME.svg)](" (site.url) (badge) "/USERNAME)"
            } }
            p { "The same data is available " a href={ "/api/" (location.slug) ".json" } { "as JSON" } "." }
        },
    )
}

pub fn pending(site: &Site, location: &Location) -> Html {
    message(
        site,
        &location.title,
        html! {
            "This ranking is still being collected from GitHub. Check back in a few hours, or see "
            a href="/" { "the other countries and regions" } "."
        },
    )
}

pub fn not_found(site: &Site) -> Html {
    message(
        site,
        "Page not found",
        html! { "There is nothing here. Try " a href="/" { "the list of countries and regions" } "." },
    )
}

fn message(site: &Site, title: &str, body: Html) -> Html {
    page(
        site,
        Meta {
            title,
            description: title,
            path: None,
        },
        html! { h1 { (title) } p.lead { (body) } },
    )
}

pub fn faq(site: &Site, consider: usize) -> Html {
    page(
        site,
        Meta {
            title: "FAQ",
            description: "How the rankings work, and why someone may be missing.",
            path: Some("/faq"),
        },
        html! {
            h1 { "FAQ" }
            h2 #counts { "What is counted?" }
            p {
                b { "Commits" } " are commits to public repositories that GitHub credits to a user "
                "over the last year. " b { "Public contributions" } " add pull requests, issues and "
                "reviews. " b { "All contributions" } " add private activity, for users who chose "
                "to show it on their profile."
            }
            h2 #limits { "Is anyone removed for having too many commits?" }
            p {
                "No. Every count is ranked as GitHub reports it. That means some of the highest "
                "counts come from automation, such as scheduled data updates. The ranking shows "
                "how much an account commits, not how much work went into it."
            }
            h2 #missing { "Why am I not listed?" }
            ul {
                li {
                    "GitHub can't sort users by commits. Each ranking takes the "
                    (thousands(consider as u64)) " most-followed users of a place and ranks those, "
                    "so you need enough followers to be counted. Each page shows how many."
                }
                li { "Each page lists the top " (LISTED) ". A badge shows your rank even below that." }
                li {
                    "Your GitHub profile's location doesn't name the country or one of its larger "
                    "cities. Adding the country's name usually helps."
                }
                li { "Your data is a few days old. Rankings are refreshed one after another." }
            }
            h2 #profile { "Why does my count differ from my profile?" }
            p {
                "Your profile adds all kinds of contributions together, and may include private "
                "ones. Compare it with the Public contributions or All contributions tab."
            }
            h2 #twice { "Why is someone listed in several countries?" }
            p {
                "Locations on GitHub are free text. Someone who names several places is ranked "
                "in each of them."
            }
            @if let Some(contact) = &site.contact {
                h2 #removal { "How do I get removed?" }
                p { "Send your GitHub login to " a href={ "mailto:" (contact) } { (contact) } "." }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
