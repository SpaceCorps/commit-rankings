//! SVG rank badges for profile READMEs.

use maud::{Html, html};

const LABEL_COLOR: &str = "#3a3a3a";

/// Rough width of 11px Verdana, which is close enough because `textLength`
/// makes the browser fit the text to it.
fn text_width(text: &str) -> usize {
    let tenths: usize = text
        .chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ' ' | '\'' => 38,
            'f' | 'r' | 't' | '(' | ')' | '-' => 48,
            'm' | 'w' | 'M' | 'W' => 100,
            '#' | 'A'..='Z' => 78,
            c if c.is_ascii() => 68,
            _ => 90,
        })
        .sum();
    tenths.div_ceil(10)
}

pub fn render(label: &str, place: &str, rank: Option<usize>) -> Html {
    let message = match rank {
        Some(rank) => format!("#{rank} {place}"),
        None => format!("unranked {place}"),
    };
    // Dark text on gold, silver and bronze, white on the rest.
    let (color, ink) = match rank {
        Some(1) => ("#e8b923", "#1c1c1c"),
        Some(2) => ("#c0c4c9", "#1c1c1c"),
        Some(3) => ("#d9935a", "#1c1c1c"),
        Some(_) => ("#a63c0b", "#fff"),
        None => ("#6b6b6b", "#fff"),
    };
    let (label_text, message_text) = (text_width(label), text_width(&message));
    let (label_box, message_box) = (label_text + 12, message_text + 12);
    let width = label_box + message_box;
    let title = format!("{label}: {message}");
    html! {
        svg xmlns="http://www.w3.org/2000/svg" width=(width) height="20" role="img" aria-label=(title) {
            title { (title) }
            clipPath id="r" { rect width=(width) height="20" rx="3" {} }
            g clip-path="url(#r)" {
                rect width=(label_box) height="20" fill=(LABEL_COLOR) {}
                rect x=(label_box) width=(message_box) height="20" fill=(color) {}
            }
            g font-family="Verdana,Geneva,DejaVu Sans,sans-serif" font-size="11" {
                text x="6" y="14" fill="#fff" textLength=(label_text) { (label) }
                text x=(label_box + 6) y="14" fill=(ink) textLength=(message_text) { (message) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_rank_and_escapes() {
        let svg = render("commits", "A & B", Some(1)).into_string();
        assert!(svg.contains("#1 A &amp; B"), "{svg}");
        assert!(
            render("commits", "Chad", None)
                .into_string()
                .contains("unranked Chad")
        );
    }
}
