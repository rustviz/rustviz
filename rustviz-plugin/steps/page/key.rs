//! The book and playground ship the same small crops of a real timeline.
//! To add a row, give its SVG the mark's data-sample and a viewBox on
//! steps/4/key.rs (or point data-example at another steps fixture).
//! Regenerate just the SVG contents with
//! RV_UPDATE_KEY=1 cargo test -p rustviz-plugin --test steps page::key
use super::{draw, Document, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// Group by what the reader sees. Connectors share the line brushes,
// and temporary names use the same styling as column headings.
fn kind<'a>(mark: Node<'a, 'a>) -> &'a str {
    match mark.attribute("data-rv-kind").unwrap() {
        "line" | "connector" => mark.attribute("data-rv-state").unwrap(),
        "dot" if mark.attribute("data-rv-drop") == Some("true") => "drop",
        "arrow" if mark.attribute("data-rv-var") == Some("caller") => "from-caller",
        "arrow" if mark.attribute("data-rv-to") == Some("caller") => "to-caller",
        "arrow" => mark.attribute("data-rv-event").unwrap(),
        "temporary" => "header",
        other => other,
    }
}

// The separately published compiler plugin has no client assets.
fn key_path() -> Option<PathBuf> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-lib");
    lib.is_dir().then(|| lib.join("src/key/key.html"))
}

// Check *all* the page examples, including kinds that the sampler
// doesn't yet know how to illustrate.
pub(super) fn check_coverage(timeline: &Document<'_>) {
    let Some(path) = key_path() else { return };
    let html = std::fs::read_to_string(path).unwrap();
    let key = Document::parse(&html).unwrap();
    for mark in timeline
        .descendants()
        .filter(|m| m.has_attribute("data-rv-kind"))
    {
        let name = kind(mark);
        assert!(
            key.descendants()
                .any(|n| n.has_tag_name("svg") && n.attribute("data-sample") == Some(name)),
            "no drawing key entry for {name}"
        );
    }
}

#[test]
fn key_samples_match_rendered_marks() {
    let Some(path) = key_path() else { return };
    let mut pages = BTreeMap::from([("4/key", draw("4/key"))]);
    let html = std::fs::read_to_string(&path).unwrap();
    let key = Document::parse(&html).unwrap();
    let mut fresh = html.clone();
    for sample in key.descendants().filter(|n| n.has_tag_name("svg")).rev() {
        let name = sample.attribute("data-sample").unwrap();
        assert!(sample.has_attribute("viewBox"), "missing crop for {name}");
        assert!(sample
            .attribute("aria-label")
            .is_some_and(|s| !s.is_empty()));
        let term = sample.parent_element().unwrap();
        let words = term.next_sibling_element().unwrap();
        assert!(
            term.has_tag_name("dt")
                && words.has_tag_name("dd")
                && words
                    .descendants()
                    .any(|n| n.is_text() && !n.text().unwrap().trim().is_empty()),
            "missing explanation for {name}"
        );

        let example = sample.attribute("data-example").unwrap_or("4/key");
        let page = pages.entry(example).or_insert_with(|| draw(example));
        let svg = page["timeline_panel"].as_str().unwrap();
        let timeline = Document::parse(svg).unwrap();
        let mark = timeline
            .descendants()
            .find(|m| {
                m.has_attribute("data-rv-kind")
                    && kind(*m) == name
                    && sample
                        .attribute("data-label")
                        .is_none_or(|s| m.attribute("data-rv-label") == Some(s))
            })
            .unwrap_or_else(|| panic!("{example}.rs has no example of {name}"));

        // Keep the drawing's paint and geometry. Leave out tooltip
        // links, identities and transparent pointer targets.
        let mut ink = String::from("<g");
        for attr in ["fill", "stroke"] {
            if let Some(value) = mark.attribute(attr) {
                ink.push_str(&format!(r#" {attr}="{value}""#));
            }
        }
        ink.push('>');
        for node in mark
            .children()
            .filter(|n| n.attribute("class") != Some("hit"))
        {
            ink.push_str(&svg[node.range()]);
        }
        ink.push_str("</g>");
        let cut = sample.range();
        assert!(
            html[cut.clone()].ends_with("</svg>"),
            "use an explicit </svg> for {name}"
        );
        let start = cut.start + html[cut.clone()].find('>').unwrap() + 1;
        fresh.replace_range(start..cut.end - "</svg>".len(), &ink);
    }
    if std::env::var("RV_UPDATE_KEY").as_deref() == Ok("1") {
        std::fs::write(path, fresh).unwrap();
    } else {
        assert!(
            html == fresh,
            "outdated illustrations, rerun with RV_UPDATE_KEY=1"
        );
    }
}
