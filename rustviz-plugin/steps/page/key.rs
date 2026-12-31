//! The book and playground ship the same small crops of a real timeline.
//! To add a row, give its SVG the mark's data-sample and a viewBox on
//! steps/4/key.rs (or point data-example at another steps fixture).
//! Regenerate just the SVG contents with
//! RV_UPDATE_KEY=1 cargo test -p rustviz-plugin --test steps page::key::key_samples_match_rendered_marks
use super::{draw, Document, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// Use both shape and intensity. A sample of an insertion answer
// must itself carry a checked answer on the page.
fn kind<'a>(mark: Node<'a, 'a>) -> &'a str {
    match mark.attribute("data-rv-kind").unwrap() {
        "line" => {
            assert!(!mark.has_attribute("opacity"));
            assert!(super::details(mark)["items"][0]["fact"]["Gap"].is_array());
            mark.attribute("data-rv-state").unwrap()
        }
        // Where its state is settled a join looks like an answer. The
        // page check decides where. The key explains both alike.
        "connector" if !mark.has_attribute("opacity") => mark.attribute("data-rv-state").unwrap(),
        "scope" | "connector" => {
            assert_eq!(mark.attribute("opacity"), Some("0.32"));
            assert!(!mark.has_attribute("data-rv-state"));
            "faded"
        }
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
                    && (name == "faded" || m.attribute("data-rv-kind") != Some("connector"))
                    && sample
                        .attribute("data-label")
                        .is_none_or(|s| m.attribute("data-rv-label") == Some(s))
            })
            .unwrap_or_else(|| panic!("{example}.rs has no example of {name}"));

        if name == "faded" {
            let line = mark
                .children()
                .find(|n| n.attribute("class") != Some("hit"))
                .unwrap();
            let label = match (
                super::faded(mark).join(" ").as_str(),
                line.attribute("stroke-dasharray"),
            ) {
                ("5", None) => "Faded thick line",
                ("1.6 1.6", None) => "Faded double line",
                ("4", Some("0 7")) => "Faded dotted line",
                ("1.6 1.6", Some("4 3")) => "Faded short dashes",
                _ => panic!("unrecognized join"),
            };
            assert_eq!(sample.attribute("aria-label"), Some(label));
        }

        // Even an exact sample could show blank space after a
        // change to a fixture. Keep its whole line crop on the ink.
        if matches!(
            mark.attribute("data-rv-kind"),
            Some("line" | "scope" | "connector")
        ) {
            let coords = |raw: &str| {
                raw.split([' ', ','])
                    .map(|s| s.parse::<usize>().unwrap())
                    .collect::<Vec<_>>()
            };
            let view = coords(sample.attribute("viewBox").unwrap());
            let [left, top, width, height] = view[..] else {
                panic!("missing viewBox")
            };
            assert!(width > 0 && height > 0);
            for path in mark
                .children()
                .filter(|n| n.attribute("class") != Some("hit"))
            {
                let line = coords(path.attribute("points").unwrap());
                let [x, y, x2, end] = line[..] else {
                    panic!("expected a vertical line")
                };
                assert!(
                    x == x2 && left < x && x < left + width && y <= top && top + height <= end,
                    "empty or clipped sample for {name}"
                );
            }
        }

        // Keep the drawing's paint and geometry. Leave out tooltip
        // links, identities and transparent pointer targets.
        let mut ink = String::from("<g");
        for attr in ["fill", "stroke", "opacity"] {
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

#[test]
fn each_kind_has_its_own_visible_explanation() {
    let Some(path) = key_path() else { return };
    let html = std::fs::read_to_string(path).unwrap();
    let key = Document::parse(&html).unwrap();
    let panel = key.root_element();
    let section = |name| panel.children().find(|n| n.has_tag_name(name)).unwrap();
    // A descendant search also finds text under a template. Read the
    // direct children, allowing only the inline emphasis in the words.
    let text = |node: Node<'_, '_>| {
        let mut s = String::new();
        for n in node.descendants().skip(1) {
            if n.is_text() {
                s.push_str(n.text().unwrap());
            } else {
                assert!(
                    (n.has_tag_name("b") || n.has_tag_name("code")) && n.attributes().len() == 0
                );
            }
        }
        s
    };
    assert!(!key
        .descendants()
        .any(|n| n.has_tag_name("template") || n.has_attribute("hidden")));
    assert_eq!(
        text(section("p")),
        "Each variable that's drawn has a column. Where you can add a statement, an unfaded line tells you what you can do with the variable. Hover over a line, dot or arrow, or tap it, to see what it means."
    );
    let parts: Vec<_> = panel
        .children()
        .filter(Node::is_element)
        .map(|n| n.tag_name().name())
        .collect();
    assert_eq!(parts, ["div", "p", "dl", "strong", "ul"]);
    assert_eq!(
        text(section("div").first_element_child().unwrap()),
        "How to read a drawing."
    );
    assert_eq!(text(section("strong")), "What isn't drawn");
    let labels: Vec<_> = section("dl")
        .descendants()
        .filter(|n| n.has_tag_name("svg"))
        .map(|n| n.attribute("aria-label").unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Thick line",
            "Double line",
            "Dotted line",
            "Short dashes",
            "Faded thick line",
            "Faded double line",
            "Faded dotted line",
            "Faded short dashes",
            "Dot",
            "Thick arrow",
            "Thin arrow",
            "Thin dashed arrow",
            "Dashed arrow back",
            "Dot with a triangle",
            "Arrow coming in from above",
            "Arrow turning up",
            "Italic f",
            "Numbered diamond, 1",
            "x subscript 1",
            "x subscript 2",
        ]
    );
    let mut rows = section("dl").children().filter(Node::is_element);
    for (samples, words) in [
        ("full_privilege", "You can read the variable or borrow it mutably."),
        ("partial_privilege", concat!(
            "You can read the variable, but not borrow it mutably. ",
            "While it's borrowed, you can't move it either."
        )),
        ("hidden", "The variable has a value, but here its name means another variable."),
        ("full_privilege_uninit", concat!(
            "You can't use the variable here: it isn't set yet, its value has moved, ",
            "or what it refers to has changed or gone. You may still be able to give it a new value."
        )),
        ("faded faded faded faded", "This just joins the marks. It says nothing about using the variable here."),
        ("dot", "Something happens to the variable here."),
        ("move", "A value moves, for example a String."),
        ("copy", "A value that can be copied, such as a number, is passed on."),
        ("borrow", "A variable is borrowed immutably. The arrow leads away from it."),
        ("end_borrow", concat!(
            "That borrow ends. The arrow leads back to the variable that was borrowed. ",
            "A borrow for a single call has no arrow back: it ends when the call returns."
        )),
        ("drop", "A value is dropped, for example a String."),
        ("from-caller to-caller", "A value comes from the caller or goes back to it."),
        ("fn", "A function call. One call can have several."),
        ("build", "A value that's being put together, for example a struct or a tuple."),
        ("header header", "Two variables with the same name, numbered in the order of their declarations."),
    ] {
        let term = rows.next().unwrap();
        let explanation = rows.next().unwrap();
        assert!(term.has_tag_name("dt") && explanation.has_tag_name("dd"));
        let illustrations: Vec<_> = term.children().filter(Node::is_element).map(|n| {
            assert!(n.has_tag_name("svg"));
            n.attribute("data-sample").unwrap()
        }).collect();
        assert_eq!(illustrations.join(" "), samples);
        if samples.starts_with("faded") {
            assert_eq!(term.attribute("aria-label"), Some("Faded line"));
        }
        assert_eq!(text(explanation), words, "{samples}");
    }
    assert!(rows.next().is_none());
    let omissions: Vec<_> = section("ul")
        .children()
        .filter(Node::is_element)
        .map(|n| {
            assert!(n.has_tag_name("li"));
            text(n)
        })
        .collect();
    assert_eq!(omissions, [
        "A number, bool or char that's only read in a calculation or comparison: next(x) has an arrow from x, next(x + 1) has none.",
        "Numbers, bool, char and () that go straight from one call into another.",
        "A call that neither takes nor gives back anything the drawing shows, such as hello().",
    ]);
}

#[test]
fn a_borrow_and_its_end_can_both_point_left() {
    let page = draw("15/key");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (event, from, to) in [("borrow", "price", "view"), ("end_borrow", "last", "price")] {
        let arrow = super::marks(&doc, "arrow")
            .find(|n| {
                n.attribute("data-rv-event") == Some(event)
                    && n.attribute("data-rv-label") == Some(from)
            })
            .unwrap();
        assert_eq!(arrow.attribute("data-rv-to-label"), Some(to));
        let shaft = arrow
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        let x: Vec<_> = shaft
            .attribute("points")
            .unwrap()
            .split_whitespace()
            .map(|p| p.split_once(',').unwrap().0.parse::<usize>().unwrap())
            .collect();
        assert!(x.first().unwrap() > x.last().unwrap());
    }
}
