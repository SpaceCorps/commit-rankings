//! The places the site ranks, and the GitHub search query for each.

use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Location {
    pub slug: String,
    pub title: String,
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    location: Vec<Location>,
}

static LOCATIONS: LazyLock<Vec<Location>> = LazyLock::new(|| {
    let file: File =
        toml::from_str(include_str!("../locations.toml")).expect("locations.toml is valid");
    file.location
});

/// The place without search terms: everyone.
pub const WORLDWIDE: &str = "worldwide";

pub fn all() -> &'static [Location] {
    &LOCATIONS
}

pub fn find(slug: &str) -> Option<&'static Location> {
    all().iter().find(|l| l.slug == slug)
}

impl Location {
    /// The GitHub user search for this place. Worldwide has no terms, so it
    /// matches every user.
    pub fn query(&self) -> String {
        let mut query = String::from("type:user");
        for term in &self.include {
            query.push_str(&format!(" location:{term}"));
        }
        for term in &self.exclude {
            query.push_str(&format!(" -location:{term}"));
        }
        query
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn slugs_are_unique_and_url_safe() {
        let mut seen = HashSet::new();
        for l in all() {
            assert!(seen.insert(&l.slug), "{} is listed twice", l.slug);
            assert!(
                l.slug.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{}",
                l.slug
            );
        }
    }

    #[test]
    fn only_worldwide_has_no_terms() {
        for l in all() {
            assert_eq!(l.include.is_empty(), l.slug == "worldwide", "{}", l.slug);
        }
    }

    #[test]
    fn excluded_terms_are_negated() {
        let query = find("mongolia").unwrap().query();
        assert!(query.contains(" location:mongolia"), "{query}");
        assert!(query.contains(" -location:inner+mongolia"), "{query}");
    }
}
