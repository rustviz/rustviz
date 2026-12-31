//! The book and playground ship the same small crops of a real timeline.
//! To add a row, give its SVG the mark's data-sample and a viewBox on
//! steps/4/key.rs (or point data-example at another steps fixture).
//! Regenerate just the SVG contents with
//! RV_UPDATE_KEY=1 cargo test -p rustviz-plugin --test steps page::key::key_samples_match_rendered_marks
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

#[test]
fn the_key_describes_moving_a_box_and_calls_with_and_without_arrows() {
    let Some(path) = key_path() else { return };
    let html = std::fs::read_to_string(path).unwrap();
    let key = Document::parse(&html).unwrap();
    let text = |node: Node<'_, '_>| {
        node.descendants()
            .filter(Node::is_text)
            .filter_map(|n| n.text())
            .collect::<String>()
    };
    let caption = |name: &str| {
        let words = key
            .descendants()
            .find(|n| n.attribute("data-sample") == Some(name))
            .unwrap()
            .parent_element()
            .unwrap()
            .next_sibling_element()
            .unwrap();
        text(words)
    };

    // Neither transfer nor destruction requires a String. The borrower
    // needn't be another variable, and a direct call can include the end.
    let page = draw("15/key");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["drawn"] == true));
    let has = |sample, line, name| {
        doc.descendants()
            .any(|m| super::at(m, line, name) && kind(m) == sample)
    };
    assert!(has("move", "9", "b"));
    assert!(has("drop", "15", "c"));
    assert!(has("borrow", "10", "c") && has("fn", "10", "println!"));
    assert_eq!(caption("move"), "A value moves, for example a String.");
    assert_eq!(caption("drop"), "A value is dropped, for example a String.");
    assert_eq!(caption("borrow"), "A variable is borrowed immutably.");
    assert_eq!(caption("end_borrow"), "The borrow ends.");
    assert_eq!(
        caption("full_privilege_uninit"),
        concat!(
            "You can't use the variable here: it isn't set yet, its value has moved, ",
            "or what it refers to has changed or gone."
        )
    );
    assert_eq!(
        caption("build"),
        "A struct, tuple or enum value that's being put together."
    );

    let omissions: Vec<_> = key
        .descendants()
        .filter(|n| n.has_tag_name("li"))
        .map(text)
        .collect();
    assert_eq!(omissions.len(), 3);
    assert_eq!(
        omissions[2],
        "A call that neither takes nor gives back anything the drawing shows, such as hello()."
    );

    // next(x) has an input. next(x + 1), next(next(0)) and hello()
    // leave no transfer or call sign on the timeline.
    assert!(has("copy", "11", "x") && has("fn", "11", "next"));
    for line in ["12", "13", "14"] {
        assert!(!doc.descendants().any(|n| {
            matches!(n.attribute("data-rv-kind"), Some("arrow" | "fn"))
                && n.attribute("data-rv-line") == Some(line)
        }));
    }
}
