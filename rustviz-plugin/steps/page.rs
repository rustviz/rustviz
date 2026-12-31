//! Check examples in the serialized page, including action identity,
//! placement and links in browser coordinates.
use super::{json, output, Path, Value};
use roxmltree::{Document, Node};
use std::collections::BTreeSet;

fn draw(example: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("steps")
        .join(example)
        .with_extension("rs");
    let page = output("page", example, &path);
    let mut ids = BTreeSet::new();
    for field in ["code_panel", "timeline_panel"] {
        let doc = Document::parse(page[field].as_str().unwrap()).unwrap();
        let height = format!("{}px", page["height"]);
        assert_eq!(
            doc.root_element().attribute("height"),
            Some(height.as_str())
        );
        for el in doc.descendants().filter(|e| e.has_attribute("data-rv-id")) {
            assert!(ids.insert(el.attribute("data-rv-id").unwrap().to_owned()));
            if field == "timeline_panel" {
                let d = details(el);
                let items = d["items"].as_array().unwrap();
                let text = items
                    .iter()
                    .map(|i| i["text"].as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(" ");
                assert_eq!(el.attribute("data-tooltip-text"), Some(text.as_str()));
                assert!(!items.is_empty());
                for item in items {
                    assert!(item["fact"].is_object());
                    for i in item["pieces"].as_array().unwrap() {
                        assert!(!d["pieces"][i.as_u64().unwrap() as usize - 1]
                            .as_array()
                            .unwrap()
                            .is_empty());
                    }
                }
            }
        }
    }
    for record in page["inventory"].as_array().unwrap() {
        assert_eq!(record["drawn"], record["decision"] == "Inside");
        assert_ne!(record["notice"], "Unchecked");
    }
    page
}

fn details(n: Node<'_, '_>) -> Value {
    serde_json::from_str(n.attribute("data-rv-details").unwrap()).unwrap()
}

fn marks<'a>(doc: &'a Document<'a>, kind: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    doc.descendants()
        .filter(move |e| e.attribute("data-rv-kind") == Some(kind))
}

fn at(n: Node<'_, '_>, line: &str, subject: &str) -> bool {
    n.attribute("data-rv-line") == Some(line) && n.attribute("data-rv-label") == Some(subject)
}

#[test]
fn an_unkept_result_has_a_column_and_an_onward_move_has_a_sign() {
    let page = draw("4/book");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&timeline, "temporary").count(), 1);
    assert!(
        marks(&timeline, "fn").any(|n| n.attribute("data-tooltip-text")
            == Some("s moves into keep. keep moves a String into take."))
    );
    let replacement = marks(&timeline, "dot").find(|&n| at(n, "14", "x")).unwrap();
    assert_eq!(replacement.attribute("data-rv-drop"), Some("true"));
    let items = details(replacement);
    assert_eq!(
        items["items"][0]["text"],
        "The String that x owned is dropped here."
    );
    assert_eq!(
        items["items"][1]["text"],
        "String::from moves a String into x."
    );
    assert!(marks(&timeline, "dot")
        .find(|&n| at(n, "13", "x"))
        .unwrap()
        .attribute("data-rv-drop")
        .is_none());
    let long = marks(&timeline, "connector")
        .find(|e| e.attribute("data-rv-label") == Some("x"))
        .unwrap();
    assert_eq!(long.attribute("data-rv-state"), Some("full_privilege"));
    assert!(!long.has_attribute("data-rv-details"));
}

#[test]
fn self_loops_get_distinct_heights_and_neighbors_get_separate_columns() {
    let page = draw("4/tracks");
    assert!(page.get("notes").is_none());
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let loops = marks(&timeline, "arrow")
        .filter(|n| n.attribute("data-rv-var") == n.attribute("data-rv-to"))
        .map(|n| {
            let shaft = n
                .children()
                .find(|c| c.attribute("class") == Some("shaft arrow-shaft"))
                .unwrap();
            let p = shaft
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>();
            assert_eq!(p.len(), 8);
            assert_eq!(p.iter().collect::<BTreeSet<_>>().len(), 8);
            p
        })
        .collect::<Vec<_>>();
    assert_eq!(loops.len(), 2);
    assert_ne!(loops[0], loops[1]);
    let headers = marks(&timeline, "header")
        .filter(|n| n.attribute("data-rv-line") == Some("9"))
        .map(|n| n.first_element_child().unwrap().attribute("x").unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(headers.len(), 2);
    assert_eq!(
        marks(&timeline, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some("6"))
            .count(),
        9
    );
}

#[test]
fn two_unit_writes_have_distinct_evidence_and_utf16_ranges_ignore_the_gutter() {
    let page = draw("4/tokens");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let items = marks(&timeline, "dot")
        .filter(|&n| at(n, "6", "u"))
        .map(|n| {
            let detail = details(n);
            assert_eq!(detail["items"].as_array().unwrap().len(), 1);
            detail["items"][0].clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["text"], items[1]["text"]);
    assert_ne!(items[0]["fact"], items[1]["fact"]);
    assert!(marks(&timeline, "arrow").any(|n| at(n, "11", "literal")));
    let transfer = marks(&timeline, "arrow")
        .find(|&n| at(n, "18", "r#type"))
        .unwrap();
    assert_eq!(
        details(transfer)["pieces"],
        json!([[[18, 26, 32]], [[18, 17, 23]]])
    );
    assert!(marks(&timeline, "header").any(|n| at(n, "15", "ordinary")));
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    assert!(code
        .descendants()
        .any(|n| n.is_text() && n.text() == Some("\"< & >\"")));
}

#[test]
fn omitted_rows_shift_dates_and_one_notice_groups_just_the_affected_names() {
    let page = draw("4/neighbors");
    assert_eq!(
        page["notes"],
        json!([
            "Not drawn, because this version only shows simple moves and copies: `borrow`, `flow`.",
            "Not drawn, because too much happens on one line: `busy`."
        ])
    );
    let code = page["code_panel"].as_str().unwrap();
    assert!(!code.contains("hidden"));
    assert!(code.contains("quiet"));
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&timeline, "line").all(|n| n.attribute("data-rv-line-end") != Some("11")));
    assert!(marks(&timeline, "line")
        .any(|n| n.attribute("data-tooltip-text") == Some("s moved on L10, so you can’t use s.")));
}

#[test]
fn nested_results_stand_by_the_call_they_feed() {
    let page = draw("2/results");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["8", "12", "16"] {
        let sign = |name| {
            let mark = marks(&timeline, "fn").find(|&n| at(n, row, name)).unwrap();
            let text = mark.last_element_child().unwrap();
            let coord = |key: &str| text.attribute(key).unwrap().parse::<usize>().unwrap();
            (coord("x"), coord("y"))
        };
        let (x, y) = sign("id");
        assert_eq!(sign("String::from"), (x + 24, y));
    }
}

#[test]
fn a_qualified_path_is_visible_in_both_hovers() {
    let page = draw("3/paths");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (kind, caption) in [
        ("fn", "<Text>::from"),
        ("arrow", "<Text>::from moves a String to the caller."),
    ] {
        let mark = marks(&timeline, kind)
            .find(|&n| at(n, "12", "<Text>::from"))
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"), Some(caption));
        assert_eq!(details(mark)["pieces"], json!([[[12, 4, 16]]]));
    }
}

#[test]
fn all_review_files_have_both_panels_and_a_complete_inventory() {
    for file in [
        "1/admit",
        "1/room",
        "1/authors",
        "1/boundary",
        "2/gaps",
        "2/pending",
        "2/results",
        "2/dates",
        "3/replace",
        "3/unit",
        "3/paths",
        "3/copies",
    ] {
        let page = draw(file);
        let entries = page["inventory"].as_array().unwrap();
        let rows = super::trace("membership", file);
        assert_eq!(entries.len(), rows.len());
        for (e, r) in entries.iter().zip(rows) {
            for key in ["name", "owner", "heading", "decision"] {
                assert_eq!(e[key], r[key]);
            }
        }
    }
}

#[test]
fn following_an_arrow_chain_follows_one_value() {
    let page = draw("4/order");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let heights = |line: &str, name: &str| {
        marks(&tl, "dot")
            .filter(|&n| at(n, line, name))
            .map(|n| {
                n.first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<i32>()
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    for (line, name) in [
        ("4", "b"),
        ("8", "b"),
        ("14", "b"),
        ("15", "b"),
        ("26", "x"),
    ] {
        let ys = heights(line, name);
        assert_eq!(ys.len(), 2, "{name} on {line}");
        assert!(ys[0] < ys[1]);
    }
    // Old b reaches c before a takes its place. New b is a's
    // value, so there is a single readable path a -> b -> c.
    assert_eq!(heights("8", "c"), [heights("8", "b")[0]]);
    assert_eq!(heights("8", "a"), [heights("8", "b")[1]]);
    let chain = heights("11", "b");
    assert_eq!(chain.len(), 1);
    assert_eq!(chain, heights("11", "a"));
    assert_eq!(chain, heights("11", "c"));
    assert_eq!(heights("15", "d"), [heights("15", "b")[1]]);
    for (line, name) in [("4", "b"), ("26", "x")] {
        let key = marks(&tl, "dot")
            .find(|&n| at(n, line, name))
            .unwrap()
            .attribute("data-rv-var");
        let ys = heights(line, name);
        assert!(
            marks(&tl, "connector").any(|n| {
                let segment = n.first_element_child().unwrap();
                let path = segment.attribute("points").unwrap();
                let ends: Vec<i32> = path
                    .split_whitespace()
                    .map(|p| p.split_once(',').unwrap().1.parse().unwrap())
                    .collect();
                n.attribute("data-rv-var") == key
                    && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                    && ends == ys
            }),
            "missing moved interval for {name} on {line}"
        );
    }
}

#[test]
fn a_tail_call_returning_unit_shows_only_the_argument_transfer() {
    let page = draw("4/order");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let on_tail = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some("21");
    let arrows: Vec<_> = marks(&tl, "arrow").filter(on_tail).collect();
    assert_eq!(arrows.len(), 1);
    assert_eq!(
        arrows[0].attribute("data-tooltip-text"),
        Some("s moves into take.")
    );
    assert_eq!(marks(&tl, "fn").filter(on_tail).count(), 1);
    let unused = marks(&tl, "dot").find(|&n| at(n, "20", "n")).unwrap();
    assert_eq!(
        unused.attribute("data-tooltip-text"),
        Some("n is copied, but the copy isn't used.")
    );
}
