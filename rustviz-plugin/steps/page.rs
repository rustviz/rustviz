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
    let neg = marks(&timeline, "arrow")
        .find(|&n| at(n, "11", "literal"))
        .unwrap();
    assert_eq!(details(neg)["pieces"], json!([[[11, 8, 11]]]));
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
        json!(["Not drawn, because too much happens on one line: `busy`."])
    );
    let code = page["code_panel"].as_str().unwrap();
    assert!(!code.contains("hidden"));
    assert!(code.contains("quiet") && code.contains("flow"));
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&timeline, "header").any(|n| n.attribute("data-rv-label") == Some("v")));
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
        ("arrow", "The String from <Text>::from moves to the caller."),
    ] {
        let mark = marks(&timeline, kind)
            .find(|&n| at(n, "12", "<Text>::from"))
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"), Some(caption));
        assert_eq!(details(mark)["pieces"], json!([[[12, 4, 16]]]));
    }
}

#[test]
fn two_readings_of_one_module_have_separate_columns_and_shared_source_tokens() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='twice'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), include_str!("5/modules.rs")).unwrap();
    fs::write(root.join("src/shared.rs"), include_str!("5/shared.rs")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-rv-plugin"))
        .current_dir(root)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", root.join("target"))
        .args(["rv-plugin", "--lesson", "page", "--file", "src/shared.rs"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let page: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(page.get("notes").is_none());
    assert_eq!(
        page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["decision"] == "Author")
            .count(),
        4
    );
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let source = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        timeline
            .descendants()
            .filter(|e| e.attribute("class") == Some("instance"))
            .map(|e| e.text().unwrap())
            .collect::<Vec<_>>(),
        ["a::m::relay", "b::m::relay"]
    );
    let xs = marks(&timeline, "header")
        .map(|h| {
            h.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(xs.len(), 6);
    assert!(xs.windows(2).all(|p| p[0] < p[1]));
    let mut calls = BTreeSet::new();
    for el in marks(&timeline, "fn") {
        calls.insert(el.attribute("data-hash").unwrap());
    }
    assert_eq!(calls.len(), 2);
    let mut seen = 0;
    for el in source.descendants() {
        match el.attribute("class") {
            Some("fn") => {
                assert_eq!(
                    el.attribute("hash")
                        .unwrap()
                        .split_whitespace()
                        .collect::<BTreeSet<_>>(),
                    calls
                );
                seen += 1;
            }
            Some("var") => assert_eq!(
                el.attribute("data-hash")
                    .unwrap()
                    .split_whitespace()
                    .count(),
                2
            ),
            _ => {}
        }
    }
    assert_eq!(seen, 2);
    assert_eq!(
        marks(&timeline, "dot")
            .filter(|n| n.has_attribute("data-rv-destruction"))
            .count(),
        1
    );
    assert!(!page["code_panel"].as_str().unwrap().contains("hidden"));
}

#[test]
fn functions_in_const_arguments_are_checked_separately_from_their_owners() {
    let page = draw("5/nested");
    let entries = page["inventory"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|r| r["decision"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Outside", "Inside", "Outside", "Inside"]
    );
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let xs = marks(&timeline, "header")
        .map(|n| {
            n.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(xs.len(), 2);
    assert_eq!(xs[0], xs[1]);
    assert!(marks(&timeline, "header").any(|n| at(n, "6", "x")));
    assert!(marks(&timeline, "header").any(|n| at(n, "16", "y")));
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
        Some("n is copied, but the copy isn’t used.")
    );
}

#[test]
fn forwarding_does_not_step_over_an_assignment() {
    let page = draw("5/forward");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let result = |row, text| {
        let n = marks(&tl, "fn")
            .find(|n| {
                n.attribute("data-rv-line") == Some(row)
                    && n.attribute("data-tooltip-text") == Some(text)
            })
            .unwrap();
        n.last_element_child()
            .unwrap()
            .attribute("y")
            .unwrap()
            .parse::<i32>()
            .unwrap()
            - 6
    };
    let dot = |row, text| {
        marks(&tl, "dot")
            .find(|&n| at(n, row, "s") && n.attribute("data-tooltip-text").unwrap().contains(text))
            .unwrap()
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<i32>()
            .unwrap()
    };
    let after = result("7", "keep moves a String into keep.");
    let receipt = dot("7", "String::from moves a String into s.");
    assert!(dot("7", "s moves into keep.") < receipt && receipt <= after);
    let before = result("12", "String::from moves a String into keep.");
    let read = dot("12", "s moves into s.");
    assert!(before <= read && read < dot("12", "keep moves a String into s."));
}

#[test]
fn names_are_isolated_and_negative_returns_include_the_number() {
    let page = draw("5/names");
    assert!(page.get("notes").is_none());
    let code = page["code_panel"].as_str().unwrap();
    assert!(code.contains("text.code > tspan { unicode-bidi:isolate; }"));
    let src = Document::parse(code).unwrap();
    let vars: Vec<_> = src
        .descendants()
        .filter(|n| n.attribute("class") == Some("var"))
        .filter_map(|n| n.text())
        .take(6)
        .collect();
    assert_eq!(vars, ["א", "ב", "א", "גד", "הו", "גד"]);
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let x: Vec<_> = marks(&tl, "header")
        .filter(|n| n.attribute("data-rv-line") == Some("5"))
        .map(|n| {
            n.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect();
    assert_eq!(x.len(), 2);
    assert!(x[1] - x[0] >= 8 * 16 + 8);
    let literal = |row| {
        details(
            marks(&tl, "arrow")
                .find(|&n| at(n, row, "literal"))
                .unwrap(),
        )
    };
    assert_eq!(literal("7")["pieces"], json!([[[7, 22, 24]]]));
    let parts = literal("9");
    let span = parts["pieces"][0].as_array().unwrap();
    assert_eq!(span[0][1], 4);
    assert_eq!(span.last().unwrap()[0], 10);
    assert_eq!(span.last().unwrap()[1], 4);
    assert!(span.last().unwrap()[2].as_u64().unwrap() >= 7);
    let raw = marks(&tl, "arrow").find(|&n| at(n, "13", "אב")).unwrap();
    assert_eq!(
        details(raw)["pieces"],
        json!([[[13, 31, 35]], [[13, 24, 28]]])
    );
}

#[test]
fn a_literal_dot_stays_clear_and_two_drops_stay_distinct() {
    let page = draw("5/space");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = |row, name| {
        marks(&tl, "dot")
            .filter(|&n| at(n, row, name))
            .map(|n| {
                let y = n
                    .first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                (
                    y,
                    n.attribute("data-rv-destruction"),
                    n.attribute("data-tooltip-text").unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let a = dots("4", "a");
    let b = dots("4", "b");
    let c = dots("4", "c");
    assert_eq!((a.len(), b.len(), c.len()), (1, 1, 1));
    assert_eq!(a[0].0, c[0].0);
    assert_eq!(b[0].2, "b is assigned an i32.");
    assert!(b[0].0 < a[0].0, "b would be on the shaft from a to c");

    let x = dots("8", "x");
    assert_eq!(x.len(), 2);
    assert!(x[0].0 < x[1].0);
    assert!(x.iter().all(|(_, d, _)| d.is_some()) && x[0].1 != x[1].1);
    assert_eq!(
        x[0].2,
        "The String that x owned is dropped here. String::from moves a String into x."
    );
    assert_eq!(
        x[1].2,
        "x goes out of scope. The String it owns is dropped here."
    );
}

#[test]
fn a_silent_call_still_separates_an_input_from_the_forwarded_result() {
    let page = draw("5/forward");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    // take(with(s, num(1))) reads s (1), calls num (2), then with (3).
    let signs: Vec<_> = marks(&tl, "fn").filter(|&n| at(n, "21", "with")).collect();
    assert_eq!(signs.len(), 2);
    assert_ne!(
        signs[0].attribute("data-rv-id"),
        signs[1].attribute("data-rv-id")
    );
    let arrow = marks(&tl, "arrow").find(|&n| at(n, "21", "s")).unwrap();
    for (mark, text, fact) in [
        (arrow, "s moves into with.", json!({"Event":1})),
        (signs[0], "with", json!({"Function":3})),
        (
            signs[1],
            "with moves a String into take.",
            json!({"Event":3}),
        ),
    ] {
        assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        assert_eq!(details(mark)["items"][0]["fact"], fact);
    }
}

#[test]
fn heads_shafts_and_drop_notches_have_visible_paint_in_every_theme() {
    let page = draw("5/receipts");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let css = tl
        .descendants()
        .find(|n| n.has_tag_name("style"))
        .unwrap()
        .text()
        .unwrap();

    // Follow the classes in the delivered drawing to their paint rules.
    for (tag, class, rule) in [
        (
            "polyline",
            "shaft arrow-shaft",
            ".shaft { stroke:var(--rv-arrow); fill:none; stroke-linejoin:round; }",
        ),
        (
            "polygon",
            "arrow-head",
            ".arrow-head { fill:var(--rv-arrow); }",
        ),
        ("polygon", "notch", ".notch { fill:var(--rv-drop-notch); }"),
    ] {
        assert!(tl
            .descendants()
            .any(|n| n.has_tag_name(tag) && n.attribute("class") == Some(class)));
        assert!(css.contains(&format!("[data-rv-panel] {rule}")), "{rule}");
    }
    for dot in marks(&tl, "dot").filter(|n| n.has_attribute("data-rv-drop")) {
        let circle = dot.first_element_child().unwrap();
        assert_eq!(circle.attribute("fill"), Some("var(--ink)"));
        assert_eq!(
            circle.next_sibling_element().unwrap().attribute("class"),
            Some("notch")
        );
    }

    for (theme, background, arrow, notch) in [
        ("light", "#f1f1f1", "#808080", "#ffffff"),
        ("rust", "#f6f7f6", "#767676", "#ffffff"),
        ("coal", "#1d1f21", "#8e9399", "#1d1f21"),
        ("navy", "#191f26", "#8e9399", "#191f26"),
        ("ayu", "#191f26", "#8e959e", "#191f26"),
    ] {
        let selector = format!("[data-rv-theme=\"{theme}\"] {{");
        let block = css
            .split_once(&selector)
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        let paint = |name: &str| {
            let key = format!("--rv-{name}: ");
            block.split_once(&key).unwrap().1.split_once(';').unwrap().0
        };
        assert_eq!(paint("bg"), background, "{theme}");
        assert_eq!(paint("arrow"), arrow, "{theme}");
        assert_eq!(paint("drop-notch"), notch, "{theme}");
        assert_ne!(arrow, background);
        for i in 1..=12 {
            assert_ne!(paint(&format!("c{i}")), notch, "{theme} column {i}");
        }
    }
}

#[test]
fn every_scalar_keeps_its_resolved_type_and_copy_mode() {
    let page = draw("7/numbers");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, noun) in [
        ("a", "an i8"),
        ("b", "an i16"),
        ("c", "an i32"),
        ("d", "an i64"),
        ("e", "an i128"),
        ("f", "an isize"),
        ("g", "a u8"),
        ("h", "a u16"),
        ("i", "a u32"),
        ("j", "a u64"),
        ("k", "a u128"),
        ("l", "a usize"),
        ("x", "an f32"),
    ] {
        let expected = format!("The caller copies {noun} into {name}.");
        assert!(
            marks(&tl, "arrow").any(|n| n.attribute("data-tooltip-text") == Some(&expected)),
            "{expected}"
        );
    }
    for text in [
        "e is copied into saved.",
        "j is copied into saved.",
        "x is copied into y.",
        "An i8 is returned to the caller.",
        "l is copied to the caller.",
        "An f64 is returned to the caller.",
    ] {
        assert!(
            marks(&tl, "arrow").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(!marks(&tl, "dot").any(|n| n.has_attribute("data-rv-drop")));
}

#[test]
fn an_inferred_integer_a_byte_and_a_character_have_distinct_evidence() {
    let page = draw("7/inference");
    assert!(page.get("notes").is_none());
    let code = page["timeline_panel"].as_str().unwrap();
    for text in [
        "The caller copies a u64 into n.",
        "start is assigned a u8.",
        "start is copied into target.",
        "target is copied to the caller.",
        "The caller copies a char into c.",
        "byte is assigned a u8.",
        "mark is assigned a char.",
        "c is copied into mark.",
    ] {
        assert!(code.contains(text), "{text}");
    }
    let checked = super::trace("checked", "7/inference");
    assert_eq!(checked[1]["written"]["Ok"]["bindings"][0]["ty"], "U8");
    assert_eq!(checked[1]["lowered"]["Ok"]["roots"]["start"]["ty"], "U8");
    assert!(checked.iter().all(|r| r["proof"]["Ok"].is_object()));
}

#[test]
fn hidden_lines_link_both_declarations_and_the_outer_permission_returns() {
    let p = draw("8/names");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    for (row, label, text, link, state) in [
        (
            "6",
            "x₁",
            "x₁ still has its value, but here x means x₂.",
            6,
            "hidden",
        ),
        (
            "9",
            "x₁",
            "x₁ still has its value, but here x means x₃.",
            9,
            "hidden",
        ),
        (
            "8",
            "missing₁",
            "missing₁ has no value, and here missing means missing₂.",
            8,
            "full_privilege_uninit",
        ),
        (
            "7",
            "y₁",
            "y₁ moved on L6, and here y means y₂.",
            7,
            "full_privilege_uninit",
        ),
        (
            "17",
            "x₁",
            "x₁ moved on L17, and here x means x₃.",
            17,
            "full_privilege_uninit",
        ),
        (
            "29",
            "r#type₁",
            "r#type₁ moved on L27, and here r#type means r#type₂.",
            29,
            "full_privilege_uninit",
        ),
    ] {
        let mark = line(row, label);
        assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        assert_eq!(mark.attribute("data-rv-state"), Some(state));
        assert_eq!(details(mark)["items"][0]["pieces"], json!([1, 2]));
        assert_eq!(details(mark)["pieces"][1][0][0], link);
    }
    assert_eq!(
        line("10", "x₁").attribute("data-rv-state"),
        Some("full_privilege")
    );
    assert_eq!(
        line("30", "r#type₁").attribute("data-tooltip-text"),
        Some("r#type₁ moved on L27, so you can’t use r#type₁ until you assign it a new value.")
    );
    assert_eq!(
        line("6", "x₁")
            .last_element_child()
            .unwrap()
            .attribute("stroke-linecap"),
        Some("round")
    );
}

#[test]
fn a_close_without_a_drop_still_separates_two_signs() {
    let p = draw("8/operands");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, count) in [("35", 3), ("39", 2)] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, line, "pass"))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), count);
        assert!(signs
            .iter()
            .all(|&n| details(n)["items"].as_array().unwrap().len() == 1));
    }
}

#[test]
fn every_scope_closes_at_its_own_brace() {
    let p = draw("8/tails");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (label, row, start) in [
        ("c", 9, 8),
        ("b", 10, 4),
        ("d", 14, 4),
        ("c", 22, 8),
        ("b", 31, 0),
    ] {
        let dot = marks(&doc, "dot")
            .find(|&n| at(n, &row.to_string(), label))
            .unwrap();
        assert_eq!(details(dot)["pieces"], json!([[[row, start, start + 1]]]));
        assert_eq!(dot.has_attribute("data-rv-drop"), row < 15);
    }
}

#[test]
fn a_calculation_omits_just_the_reads_that_feed_it() {
    let p = draw("9/contributions");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let has = |kind, row, name, text| {
        marks(&doc, kind)
            .any(|n| at(n, row, name) && n.attribute("data-tooltip-text") == Some(text))
    };
    assert!(has("arrow", "7", "s", "s moves into size."));
    assert!(has("dot", "8", "y", "y is assigned an i32."));
    assert!(has("arrow", "9", "y", "y is copied into choose."));
    assert!(!marks(&doc, "dot")
        .any(|n| at(n, "8", "x") || at(n, "9", "x") || n.attribute("data-rv-line") == Some("22")));
    assert!(has("dot", "17", "z", "z is assigned an i32."));
    assert!(has("dot", "30", "x", "x is assigned an i32."));
    assert!(!marks(&doc, "dot").any(|n| at(n, "29", "x")));
    assert!(has(
        "dot",
        "23",
        "a",
        "a is copied, but the copy isn’t used."
    ));
    let q = draw("9/assignments");
    let doc = Document::parse(q["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["7", "9", "10", "11", "12", "13"] {
        let ds = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        assert_eq!(ds.len(), 1);
        assert_eq!(
            ds[0].attribute("data-tooltip-text"),
            Some("x is assigned an i16.")
        );
        assert_eq!(details(ds[0])["pieces"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn a_calculated_return_links_its_expression_and_keeps_its_result_type() {
    let p = draw("9/arithmetic");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let arrow = marks(&doc, "arrow")
        .find(|n| n.attribute("data-rv-line") == Some("21"))
        .unwrap();
    assert_eq!(
        arrow.attribute("data-tooltip-text"),
        Some("An i32 is returned to the caller.")
    );
    let d = details(arrow);
    assert_eq!(d["pieces"], json!([[[20, 11, 21], [21, 8, 10]]]));
    let q = draw("9/comparisons");
    let doc = Document::parse(q["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "arrow")
        .any(|n| n.attribute("data-tooltip-text") == Some("A bool is returned to the caller.")));
    assert!(!marks(&doc, "dot").any(|n| at(n, "13", "x") || at(n, "14", "y")));
}

#[test]
fn release_follows_the_copy_or_inner_destruction_and_never_transfers_a_value() {
    let page = draw("10/expiry");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let issue = marks(&doc, "arrow").find(|&n| at(n, "6", "x")).unwrap();
    assert_eq!(issue.attribute("data-rv-event"), Some("borrow"));
    assert_eq!(
        issue.attribute("data-tooltip-text"),
        Some("r borrows x immutably.")
    );
    let end = marks(&doc, "arrow").find(|&n| at(n, "7", "r")).unwrap();
    assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("r isn’t used after L7, so this immutable borrow of x ends here.")
    );
    assert_eq!(end.attribute("data-rv-to"), issue.attribute("data-rv-var"));
    assert_eq!(end.attribute("data-rv-var"), issue.attribute("data-rv-to"));
    assert_eq!(details(end)["items"][0]["fact"], json!({"Release":0}));
    let height = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let drop = marks(&doc, "dot").find(|&n| at(n, "7", "y")).unwrap();
    let released = marks(&doc, "dot").find(|&n| at(n, "7", "r")).unwrap();
    assert!(height(drop) < height(released));
    assert!(drop.has_attribute("data-rv-drop") && !released.has_attribute("data-rv-drop"));
    for (row, what) in [
        ("8", "x moved on L8"),
        ("14", "x was reassigned on L14"),
        ("23", "n went out of scope on L23"),
        ("29", "x moved on L28"),
    ] {
        let stale = marks(&doc, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            stale.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        assert_eq!(
            details(stale)["items"][0]["text"],
            format!("{what}, so you can’t use r.")
        );
        assert_eq!(details(stale)["pieces"].as_array().unwrap().len(), 4);
    }
}

#[test]
fn hidden_values_keep_their_own_loan_and_cause_of_loss() {
    let p = draw("10/hidden");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, state, sentence) in [
        (
            "7",
            "x₁",
            "hidden",
            "x₁ still has its value, but here x means x₂. x₁ is borrowed immutably by r₁.",
        ),
        (
            "12",
            "r₁",
            "full_privilege_uninit",
            "x₁ moved on L12, so you can’t use r₁, and here r means r₃.",
        ),
        (
            "13",
            "r₁",
            "full_privilege_uninit",
            "x₁ moved on L12, so you can’t use r₁.",
        ),
    ] {
        let line = marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(line.attribute("data-rv-state"), Some(state));
        assert_eq!(line.attribute("data-tooltip-text"), Some(sentence));
    }
}

#[test]
fn a_copy_kept_by_a_call_gets_an_arrow_back_but_an_address_has_one_arrow() {
    let page = draw("11/arguments");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let end = "see has returned, so this immutable borrow of x ends here.";
    for row in ["9", "19"] {
        let ret = marks(&doc, "arrow").find(|&n| at(n, row, "see")).unwrap();
        assert_eq!(ret.attribute("data-tooltip-text"), Some(end));
        assert_eq!(ret.attribute("data-rv-to-label"), Some("x"));
        assert_eq!(ret.attribute("data-rv-event"), Some("end_borrow"));
        assert_eq!(details(ret)["pieces"].as_array().unwrap().len(), 3);
    }
    let start = marks(&doc, "arrow").find(|&n| at(n, "24", "x")).unwrap();
    assert_eq!(
        start.attribute("data-tooltip-text"),
        Some("see borrows x immutably until it returns.")
    );
    assert_eq!(start.attribute("data-rv-event"), Some("borrow"));
    assert!(!marks(&doc, "arrow").any(|n| at(n, "26", "see")));
    assert!(marks(&doc, "dot")
        .any(|n| at(n, "26", "x") && n.attribute("data-tooltip-text") == Some(end)));
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let shared = marks(&doc, "line").find(|&n| at(n, "8", "x")).unwrap();
    assert_eq!(shared.attribute("data-tooltip-text"),Some("x is borrowed immutably by pair. This borrow ends on L10. While it’s borrowed, you can only read x or borrow it immutably."));
    // The waiting operands and call, then the borrow and the name
    // that supplied both operands.
    assert_eq!(
        details(shared)["pieces"],
        json!([
            [[6, 16, 17]],
            [[8, 9, 10]],
            [[8, 4, 8]],
            [[8, 12, 13]],
            [[7, 13, 14]],
            [[7, 8, 9]]
        ])
    );
    let both = marks(&doc, "line").find(|&n| at(n, "18", "x")).unwrap();
    assert_eq!(both.attribute("data-tooltip-text"),Some("x is borrowed immutably by r and pair. The last of these borrows ends on L23. While it’s borrowed, you can only read x or borrow it immutably."));
}

#[test]
fn cloning_for_replacement_ends_the_borrow_before_the_old_string_drops() {
    let page = draw("11/methods");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "15", "s"))
        .map(|n| {
            let y = n
                .first_element_child()
                .unwrap()
                .attribute("cy")
                .unwrap()
                .parse::<usize>()
                .unwrap();
            (
                y,
                n.attribute("data-tooltip-text").unwrap(),
                n.has_attribute("data-rv-drop"),
            )
        })
        .collect::<Vec<_>>();
    dots.sort_unstable();
    assert_eq!(dots.len(), 2);
    assert!(dots[0].0 < dots[1].0);
    assert_eq!(dots[0].1, "clone borrows s immutably until it returns.");
    assert!(!dots[0].2 && dots[1].2);
    assert!(dots[1].1.ends_with("clone moves a String into s."));
    let borrow = marks(&doc, "arrow").find(|&n| at(n, "15", "s")).unwrap();
    assert_eq!(details(borrow)["items"][0]["fact"], json!({"Direct":[5,1]}));
}

#[test]
fn a_joint_mark_never_crosses_a_move() {
    let page = draw("11/returns");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let short = marks(&doc, "dot")
        .filter(|&n| at(n, "9", "x"))
        .collect::<Vec<_>>();
    assert_eq!(short.len(), 1);
    assert_eq!(
        details(short[0])["items"][0]["fact"],
        json!({"Direct":[1,0]})
    );

    let y = |who, text| {
        marks(&doc, "dot")
            .find(|&n| at(n, "32", who) && n.attribute("data-tooltip-text") == Some(text))
            .unwrap()
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let start = y("x", "pass borrows x immutably until it returns.");
    let moved = y("y", "y moves into pass.");
    let end = y(
        "x",
        "pass has returned, so this immutable borrow of x ends here.",
    );
    let result = marks(&doc, "fn")
        .find(|n| {
            n.attribute("data-tooltip-text") == Some("pass moves a String into take.")
                && n.attribute("data-rv-line") == Some("32")
        })
        .unwrap()
        .last_element_child()
        .unwrap()
        .attribute("y")
        .unwrap()
        .parse::<usize>()
        .unwrap()
        - 6;
    assert!(start <= moved && moved < end && end < result);
}

fn center(dot: Node<'_, '_>) -> usize {
    dot.first_element_child()
        .unwrap()
        .attribute("cy")
        .unwrap()
        .parse()
        .unwrap()
}

fn read_only_between(doc: &Document<'_>, name: &str, from: usize, to: usize) {
    assert!(from < to);
    assert!(marks(doc, "connector").any(|c| {
        c.attribute("data-rv-label") == Some(name)
            && c.attribute("data-rv-state") == Some("partial_privilege")
            && c.first_element_child()
                .unwrap()
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .map(|p| p.split_once(',').unwrap().1.parse::<usize>().unwrap())
                .eq([from, to])
    }));
}

#[test]
fn two_addresses_share_a_return_but_keep_both_issues() {
    let pair = draw("11/holders");
    let doc = Document::parse(pair["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = marks(&doc, "dot")
        .filter(|&n| at(n, "29", "x"))
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 2);
    assert_eq!(
        details(dots[0])["items"][0]["fact"],
        json!({"Direct":[1,0]})
    );
    assert_eq!(
        details(dots[1])["items"][0]["fact"],
        json!({"Direct":[2,1]})
    );
    read_only_between(&doc, "x", center(dots[0]), center(dots[1]));
    let next = marks(&doc, "line").find(|&n| at(n, "29", "x")).unwrap();
    assert_eq!(next.attribute("data-rv-state"), Some("full_privilege"));
}

#[test]
fn a_copy_can_date_the_return_but_a_silent_result_cannot() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("siblings.rs");
    std::fs::write(
        &file,
        r#"fn choose(a: &i32, b: i32, c: i32) -> i32 { c }
fn id(b: i32) -> i32 { b }
fn copies(mut x: i32, y: i32) {
    x = choose(&x, y, y);
    x = choose(&x, x, y);
    x = choose(&x, y, id(2));
    x = choose(&x, y, 1 + 2);
}"#,
    )
    .unwrap();
    let page = output("page", "siblings", &file);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["4", "5"] {
        let x = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        let y = marks(&doc, "dot")
            .filter(|&n| at(n, row, "y"))
            .collect::<Vec<_>>();
        assert_eq!(x.len() + y.len(), 4);
        assert!(details(x[0])["items"][0]["fact"]["Direct"].is_array());
        let last_input = center(*y.last().unwrap());
        read_only_between(&doc, "x", center(x[0]), last_input);
        assert!(last_input < center(*x.last().unwrap()));
    }
    for row in ["6", "7"] {
        let x = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        assert_eq!(x.len(), 3);
        assert!(details(x[0])["items"][0]["fact"]["Event"].is_number());
        assert!(details(x[1])["items"][0]["fact"]["Release"].is_number());
        assert!(center(x[1]) < center(x[2]));
    }
}

#[test]
fn an_end_does_not_promise_access_after_its_row() {
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, holder, last) in [("40", "r", 41), ("41", "q", 42)] {
        let line = marks(&doc, "line").find(|&n| at(n, row, "x")).unwrap();
        assert_eq!(line.attribute("data-rv-state"), Some("partial_privilege"));
        assert_eq!(details(line)["items"][0]["text"], format!("x is borrowed immutably by {holder}. This borrow ends on L{last}. While it’s borrowed, you can only read x or borrow it immutably."));
    }
    let line = marks(&doc, "line").find(|&n| at(n, "42", "x")).unwrap();
    assert_eq!(line.attribute("data-rv-state"), Some("full_privilege"));
}

#[test]
fn an_end_names_just_its_own_borrow_and_never_hides_a_block() {
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let on = |row: &str| {
        marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .map(|n| {
                let y = n
                    .first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                (
                    y,
                    n.attribute("data-tooltip-text").unwrap(),
                    details(n)["items"][0]["fact"].clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut empty = on("49");
    empty.sort_by_key(|d| d.0);
    assert_eq!(empty.len(), 2);
    assert!(empty[0].0 < empty[1].0);
    assert!(empty[0].2["Event"].is_number());
    assert!(empty[1].2["Release"].is_number());
    assert_eq!(
        empty[1].1,
        "h has returned, so this immutable borrow of x ends here."
    );
    assert!(on("47")
        .iter()
        .any(|(_, text, record)| record["Direct"].is_array()
            && *text
                == "h borrows x immutably until it returns. After that, x is still borrowed."));
    assert_eq!(
        on("52")[0].1,
        "r isn’t used after L52, so this immutable borrow of x ends here, but x is still borrowed."
    );
    assert!(on("53").iter().any(|(_, text, _)| *text
        == "h has returned, so this immutable borrow of x ends here, but x is still borrowed."));
    assert!(on("29")
        .iter()
        .all(|(_, text, _)| !text.contains("still borrowed")));
}

#[test]
fn captures_are_ranges_in_literals_and_explicit_arguments_are_names() {
    let page = draw("12/templates");
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrow = |line, word| {
        details(
            marks(&doc, "arrow")
                .find(|n| {
                    n.attribute("data-rv-line") == Some(line)
                        && n.attribute("data-tooltip-text") == Some(word)
                })
                .unwrap(),
        )
    };
    let x = arrow("4", "println! borrows x immutably until it returns.");
    let y = arrow("4", "println! borrows y immutably until it returns.");
    assert_eq!(x["pieces"], json!([[[4, 15, 16]], [[4, 4, 12]]]));
    assert_eq!(y["pieces"], json!([[[4, 33, 34]], [[4, 4, 12]]]));
    assert_eq!(y["items"][0]["fact"], json!({"Direct":[2,0]}));
    assert_eq!(x["items"][0]["fact"], json!({"Direct":[3,1]}));
    let dots = marks(&doc, "dot")
        .filter(|n| n.attribute("data-rv-line") == Some("4"))
        .map(center)
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 2);
    assert_eq!(dots[0], dots[1]);
    let cafe = arrow("15", "println! borrows café immutably until it returns.");
    assert_eq!(cafe["pieces"], json!([[[15, 19, 23]], [[15, 4, 12]]]));
    let template = code
        .descendants()
        .find(|el| {
            el.attribute("class") == Some("string")
                && el.text().is_some_and(|t| t.contains("{café:?}"))
        })
        .unwrap();
    assert!(template.attribute("data-hash").is_none());
    assert!(template.children().all(|child| child.is_text()));
}

#[test]
fn one_release_arrow_links_both_captures_and_the_original_borrow() {
    let page = draw("12/borrowed");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let word = "println! has returned, so this immutable borrow of x ends here.";
    let end = marks(&doc, "arrow")
        .find(|n| n.attribute("data-tooltip-text") == Some(word))
        .unwrap();
    assert_eq!(
        details(end)["pieces"],
        json!([[[6, 4, 12]], [[4, 13, 14]], [[6, 15, 16]], [[6, 19, 20]]])
    );
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some("6"))
            .count(),
        3
    );
    assert!(
        marks(&doc, "arrow").all(|n| n.attribute("data-rv-line") != Some("12")
            || n.attribute("data-tooltip-text") != Some(word))
    );
    // On line 23 both direct arguments include their own ends.
    // Only the earlier loan behind r gets an arrow back to x.
    for kind in ["dot", "arrow"] {
        let facts = marks(&doc, kind)
            .filter(|n| n.attribute("data-rv-line") == Some("23"))
            .map(|n| details(n)["items"][0]["fact"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            facts,
            [
                json!({"Direct":[4,1]}),
                json!({"Direct":[5,2]}),
                json!({"Release":0})
            ]
        );
    }
    let page = draw("12/printing");
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("report! borrows x immutably until it returns."));
    let page = draw("12/formatting");
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("The String that x owned is dropped here. format! moves a String into x."));
}

#[test]
fn whole_values_keep_all_moves_and_only_the_retained_drops() {
    let page = draw("13/tickets");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(!marks(&doc, "dot").any(|n| n.has_attribute("data-rv-drop")));
    assert!(marks(&doc, "dot").any(
        |n| n.attribute("data-tooltip-text") == Some("first moves here. Its value isn’t kept.")
    ));
    assert!(marks(&doc, "fn")
        .any(|n| n.attribute("data-tooltip-text") == Some("The Ticket from pass isn’t kept.")));
    for text in [
        "a moved on L12, so you can’t use a until you assign it a new value.",
        "a moved on L15, so you can’t use a until you assign it a new value.",
        "b moved on L13, so you can’t use b.",
        "a holds a Ticket.",
    ] {
        assert!(
            marks(&doc, "line").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(marks(&doc, "arrow")
        .any(|n| at(n, "19", "p") && n.attribute("data-rv-event") == Some("copy")));
    let page = draw("13/parcels");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        marks(&doc, "dot")
            .filter(|n| n.has_attribute("data-rv-drop"))
            .count(),
        8
    );
    assert_eq!(marks(&doc, "temporary").count(), 2);
    for text in [
        "bag owns a Vec<Parcel>.",
        "next owns an Option<List>.",
        "p owns a (String, Parcel).",
    ] {
        assert!(
            marks(&doc, "line").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(marks(&doc, "dot").any(|n| n
        .attribute("data-tooltip-text")
        .is_some_and(|s| s.starts_with("The old value of x is dropped here."))));
    draw("13/whole_limits");
    draw("13/shelves");
}

#[test]
fn a_fresh_pair_has_two_direct_arrows_and_one_final_receipt() {
    let page = draw("14/fields");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let here = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some("11");
    assert!(!marks(&doc, "build").any(|n| here(&n)));
    let arrows: Vec<_> = marks(&doc, "arrow").filter(here).collect();
    assert_eq!(arrows.len(), 2);
    for (i, arrow) in arrows.iter().enumerate() {
        assert_eq!(arrow.attribute("data-rv-to-label"), Some("p"));
        assert_eq!(arrow.attribute("data-rv-label"), Some(["a", "b"][i]));
        assert_eq!(arrow.attribute("data-rv-event"), Some("move"));
        let who = ["a", "b"][i];
        assert_eq!(
            arrow.attribute("data-tooltip-text").unwrap(),
            format!("{who} moves into p (field {i}).")
        );
    }
    let receipts: Vec<_> = marks(&doc, "dot")
        .filter(here)
        .filter(|n| n.attribute("data-rv-label") == Some("p"))
        .collect();
    assert_eq!(receipts.len(), 2);
    assert_eq!(details(receipts[0])["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        details(receipts[1])["items"][1]["text"],
        "p now owns a Pair."
    );
    for (line, position) in [("21", "second"), ("24", "first")] {
        let transfer = marks(&doc, "arrow").find(|&n| at(n, line, "a")).unwrap();
        assert_eq!(transfer.attribute("data-rv-to-label"), Some("◇1"));
        assert!(transfer
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(position));
    }
}

#[test]
fn diamonds_link_the_actual_variant_and_the_assembly_order() {
    let page = draw("14/variants");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "dot").any(|n| at(n, "12", "tag")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("Message (Label)")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "12", "text")
        && n.attribute("data-tooltip-text") == Some("text moves into tag (field 0 of Label).")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "17", "name")
        && n.attribute("data-tooltip-text")
            == Some("name moves into ◇2, a new Message (field name).")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "17", "◇2")
        && n.attribute("data-rv-to-label") == Some("◇1")
        && n.attribute("data-tooltip-text")
            == Some("◇2 is complete. It moves into ◇1, a new Option<Message> (field 0).")));
    // Only the named field and the completed result touch ◇2.
    let signs: Vec<_> = marks(&doc, "build")
        .filter(|&n| at(n, "17", "◇2"))
        .collect();
    assert_eq!(signs.len(), 2);
    assert!(signs.iter().any(|n| n
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("Message (Order)")));

    let page = draw("14/replace_whole");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let text = "◇1 moves into p. The old value of p is dropped first.";
    for line in ["7", "12"] {
        let receipt = marks(&doc, "dot").find(|&n| at(n, line, "p")).unwrap();
        assert_eq!(receipt.attribute("data-rv-drop"), Some("true"));
        let arrow = marks(&doc, "arrow").find(|&n| at(n, line, "◇1")).unwrap();
        for mark in [receipt, arrow] {
            assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        }
        // The arrow names the exact assembly that reaches this
        // receipt. Its private order with the drop still differs.
        assert_eq!(details(arrow), details(receipt));
        let items = details(receipt);
        assert_eq!(items["items"].as_array().unwrap().len(), 1);
        let build = items["items"][0]["fact"]["Event"].as_i64().unwrap();
        let drop = receipt
            .attribute("data-rv-destruction")
            .unwrap()
            .parse::<i64>()
            .unwrap();
        assert_eq!(build - drop, if line == "7" { 1 } else { -1 });
    }
    let page = draw("14/ingredients");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(!marks(&doc, "build").any(|n| at(n, "4", "◇1")));
    assert!(marks(&doc, "build").any(|n| at(n, "5", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("calculation")));
    assert!(marks(&doc, "build").any(|n| at(n, "23", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("unit value")));
    draw("14/waiting");
}

#[test]
fn literal_fields_have_no_track_of_their_own() {
    let page = draw("14/constants");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let count = |kind, line| {
        marks(&doc, kind)
            .filter(|n| n.attribute("data-rv-line") == Some(line))
            .count()
    };
    for line in ["9", "13"] {
        assert_eq!(count("dot", line), 1);
        assert_eq!(count("arrow", line), 0);
        assert_eq!(count("build", line), 0);
    }
    for line in ["17", "18", "19"] {
        assert_eq!(count("dot", line), 2);
        assert_eq!(count("arrow", line), 1);
        assert_eq!(count("build", line), 0);
    }
    let arrow = marks(&doc, "arrow").find(|&n| at(n, "18", "n")).unwrap();
    assert_eq!(
        arrow.attribute("data-tooltip-text"),
        Some("n is copied into other (element 1).")
    );
    assert!(marks(&doc, "arrow").any(|n| at(n, "23", "◇2")
        && n.attribute("data-tooltip-text")
            == Some("◇2 is complete. It goes into ◇1, a new Option<((), i32)> (field 0).")));
    assert!(marks(&doc, "build").any(|n| at(n, "30", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("◇1 is a Reply (No).")));
}

#[test]
fn an_empty_list_can_use_its_fresh_binding_directly() {
    let page = draw("15/empty_vectors");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |n: &Node<'_, '_>, k: &str| n.attribute("data-rv-line") == Some(k);
    for kind in ["build", "fn", "arrow"] {
        assert!(!marks(&doc, kind).any(|n| line(&n, "6")));
    }
    let mut fresh = marks(&doc, "dot").filter(|n| line(n, "6"));
    assert_eq!(
        fresh.next().unwrap().attribute("data-tooltip-text"),
        Some("bag now owns an empty Vec<Ticket>.")
    );
    assert!(fresh.next().is_none());
    assert!(marks(&doc, "fn").any(|n| line(&n, "11")));
    assert!(marks(&doc, "dot").filter(|n| line(n, "17")).any(|n| {
        let text = n.attribute("data-tooltip-text").unwrap();
        text == "◇1 moves into bag. The old value of bag is dropped first."
    }));
    assert!(marks(&doc, "build").any(|n| line(&n, "17")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("◇1 is an empty Vec<String>.")));
    draw("15/which_vec");
    draw("15/empty_arguments");
}

#[test]
fn reading_during_a_reservation_has_its_own_mark_and_access() {
    let page = draw("16/reservations");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut pair = marks(&doc, "arrow")
        .filter(|&n| at(n, "4", "values"))
        .collect::<Vec<_>>();
    pair.sort_by_key(|n| {
        n.first_element_child()
            .unwrap()
            .attribute("points")
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .split_once(',')
            .unwrap()
            .1
            .parse::<usize>()
            .unwrap()
    });
    assert_eq!(pair.len(), 2);
    for (arrow, width) in pair.iter().zip(["4", "2"]) {
        let path = arrow
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        assert_eq!(path.attribute("stroke-width"), Some(width));
        assert_eq!(path.attribute("stroke-dasharray"), Some("5 3"));
        let xs = path
            .attribute("points")
            .unwrap()
            .split(' ')
            .map(|xy| xy.split_once(',').unwrap().0.parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        assert!(xs[0].abs_diff(xs[1]) >= 30);
    }
    assert_eq!(details(pair[0])["items"][0]["fact"], json!({"Event":1}));
    assert_eq!(
        details(pair[1])["items"][0]["fact"],
        json!({"Direct":[2,0]})
    );
    for (row, call, owner) in [
        ("4", "push", "values"),
        ("33", "suffix", "s"),
        ("40", "suffix", "r"),
    ] {
        let mut ends = marks(&doc, "arrow")
            .filter(|&n| at(n, row, call) && n.attribute("data-rv-event") == Some("end_borrow"));
        let end = ends.next().unwrap();
        assert!(ends.next().is_none());
        assert_eq!(end.attribute("data-rv-to-label"), Some(owner));
        let shaft = end
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        assert_eq!(shaft.attribute("stroke-width"), Some("4"));
        assert_eq!(shaft.attribute("stroke-dasharray"), Some("5 3"));
        let release = &details(end)["items"][0];
        assert!(release["fact"]["Release"].is_number());
        assert!(marks(&doc, "dot").any(|n| at(n, row, owner) && &details(n)["items"][0] == release));
    }
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "4", "values"))
        .map(|n| (center(n), details(n)))
        .collect::<Vec<_>>();
    dots.sort_by_key(|(y, _)| *y);
    assert_eq!(dots.len(), 3);
    read_only_between(&doc, "values", dots[0].0, dots[1].0);
    read_only_between(&doc, "values", dots[1].0, dots[2].0);
    assert_eq!(dots[2].1["items"][0]["fact"], json!({"Release":1}));
    assert_eq!(
        dots[2].1["items"][0]["text"],
        "The borrow of values becomes exclusive for the call and ends when push returns."
    );
    let line = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    assert_eq!(
        line("18", "s").attribute("data-rv-state"),
        Some("partial_privilege")
    );
    assert_eq!(
        line("30", "s").attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    let held = details(line("18", "s"));
    let text = held["items"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("s is borrowed immutably by old.")
            && text.contains("push_str has reserved a mutable borrow of s.")
    );
    assert_eq!(
        details(line("21", "old"))["items"][0]["text"],
        "s was borrowed exclusively on L21, so you can’t use old."
    );
    assert_eq!(
        details(line("25", "s"))["items"][0]["text"],
        "s is a mutable reference to a String. You can read or write through s."
    );
}

#[test]
fn whole_values_keep_their_borrows_and_raw_names() {
    let page = draw("15/print_whole");
    let timeline = page["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(timeline).unwrap();
    let direct = marks(&doc, "arrow")
        .find(|n| n.attribute("data-rv-line") == Some("4"))
        .unwrap();
    assert_eq!(details(direct)["items"][0]["fact"], json!({"Direct":[1,0]}));
    for word in [
        "println! borrows p immutably until it returns.",
        "println! has returned, so this immutable borrow of bag ends here.",
        "format! borrows bag immutably until it returns.",
        "format! borrows pair immutably until it returns.",
        "format! borrows name immutably until it returns.",
    ] {
        assert!(timeline.contains(word), "{word}");
    }
    let page = draw("15/raw_names");
    let timeline = page["timeline_panel"].as_str().unwrap();
    for word in [
        "r#mod::r#type",
        "r#mod::r#enum",
        "(r#match)",
        "(field r#in of r#match)",
        "(field r#where of r#match)",
        "r#Shade",
        "(r#Blue)",
        "(field r#value)",
    ] {
        assert!(timeline.contains(word), "{word}");
    }
}

#[test]
fn only_the_construct_that_stopped_the_reader_supplies_a_reason() {
    let page = draw("15/notices");
    let inventory = page["inventory"].as_array().unwrap();
    assert_eq!(
        inventory
            .iter()
            .filter(|e| e["drawn"] == true)
            .map(|e| e["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["before", "choose", "another", "after"]
    );
    assert_eq!(
        page["notes"],
        json!([
            "Not drawn, because this version only shows simple moves, copies and borrows: `pattern`, `repeat`.",
            "Not drawn, because this version doesn’t show patterns that bind a name: `inspect`.",
            "Not drawn, because an assignment has a block on the right: `replace`, `update`."
        ])
    );
}

#[test]
fn a_lowered_block_is_no_evidence_of_a_written_one() {
    let p = draw("16/reasons");
    assert_eq!(p["notes"],json!([
        "Not drawn, because this version only shows simple moves, copies and borrows: `construct`, `pair`, `ignore`.",
        "Not drawn, because an assignment has a block on the right: `braced`.",
        "Not drawn, because it’s inside an `impl`: `P::new`."
    ]));
    let reasons: Vec<_> = p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["notice"].clone())
        .collect();
    assert_eq!(
        json!(reasons),
        json!([
            null,
            "Impl",
            "Outside",
            "Outside",
            "Outside",
            "BlockAssignment",
            null
        ])
    );
}

#[test]
fn three_tests_share_a_verdict_but_keep_distinct_drop_supports() {
    let page = draw("21/successive");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "fork").count(), 5);
    assert_eq!(marks(&tl, "leg").count(), 10);
    let find = |kind, row: &str, name: &str| marks(&tl, kind).find(|&n| at(n, row, name)).unwrap();
    let dot = |row, name| find("dot", row, name);
    let tip = |n: Node<'_, '_>| n.attribute("data-tooltip-text").unwrap().to_string();
    for row in ["5", "6", "7"] {
        assert_eq!(tip(dot(row, "c")), "c is read here.");
    }
    assert_eq!(tip(dot("5", "s")), "s moves into take.");
    assert_eq!(
        tip(dot("6", "s")),
        "If s still owns a String, that String is dropped first. t moves into s."
    );
    assert_eq!(
        tip(dot("9", "s")),
        "s goes out of scope. If it still owns a String, that String is dropped here."
    );
    for (row, name, mask) in [
        ("6", "s", "30"),
        ("7", "s", "51"),
        ("9", "s", "f7"),
        ("9", "t", "cc"),
        ("9", "u", "aa"),
    ] {
        let d = dot(row, name);
        assert_eq!(d.attribute("data-rv-drop"), Some("may"));
        assert_eq!(d.attribute("data-rv-drop-ways"), Some(mask));
        let tri = d.last_element_child().unwrap();
        assert_eq!(tri.attribute("class"), Some("possible"));
        assert_eq!(tri.attribute("fill"), Some("none"));
    }
    let exits = ["u", "t", "s"].map(|name| {
        dot("9", name)
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<u32>()
            .unwrap()
    });
    assert!(exits[0] < exits[1] && exits[1] < exits[2]);
    let after: Vec<_> = marks(&tl, "line").filter(|&n| at(n, "7", "s")).collect();
    assert_eq!(after.len(), 1);
    let verdict = after[0];
    assert_eq!(
        verdict.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    assert_eq!(verdict.attribute("data-rv-ways"), Some("ff"));
    assert_eq!(
        tip(verdict),
        "s may have moved on L5, so you can’t use s until you assign it a new value."
    );
    assert_eq!(details(verdict)["pieces"][1], json!([[5, 16, 17]]));
}

#[test]
fn nested_ways_and_moves_from_distinct_arms_survive_the_join() {
    let page = draw("21/inside");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let left = marks(&tl, "arrow").find(|&n| at(n, "7", "x")).unwrap();
    let right = marks(&tl, "arrow").find(|&n| at(n, "9", "y")).unwrap();
    assert_eq!(left.attribute("data-rv-ways"), Some("1"));
    assert_eq!(right.attribute("data-rv-ways"), Some("2"));
    for (s, mask) in [("x", "6"), ("y", "5")] {
        let end = marks(&tl, "dot").find(|&n| at(n, "13", s)).unwrap();
        assert_eq!(end.attribute("data-rv-drop-ways"), Some(mask));
    }
    let after = marks(&tl, "line").find(|&n| at(n, "20", "s")).unwrap();
    assert_eq!(
        after.attribute("data-tooltip-text"),
        Some("s may have moved on L17 or L19, so you can’t use s.")
    );
    assert_eq!(details(after)["pieces"].as_array().unwrap().len(), 3);
    let page = draw("21/refill");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let dot = |row| marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
    assert_eq!(
        dot("10").attribute("data-tooltip-text"),
        Some("s goes out of scope. If it owns a String, that String is dropped here.")
    );
    assert_eq!(
        dot("26").attribute("data-tooltip-text"),
        Some("If s still owns a String, that String is dropped first. x moves into s.")
    );
    let line = |row| marks(&tl, "line").find(|&n| at(n, row, "s")).unwrap();
    assert_eq!(
        line("8").attribute("data-tooltip-text"),
        Some("s may be uninitialized, so you can’t use s.")
    );
    assert_eq!(
        line("18").attribute("data-tooltip-text"),
        Some("s owns a String.")
    );
    assert_eq!(
        line("26").attribute("data-rv-state"),
        Some("full_privilege")
    );
}

#[test]
fn distinguish_a_first_assignment_from_refilling_a_moved_slot() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("first.rs");
    std::fs::write(
        &file,
        r#"fn fill(c:bool,d:bool,x:String,y:String,z:String) {
    let mut s: String;
    if c { s=x; }
    if d { s=y; }
    s=z;
}"#,
    )
    .unwrap();
    let page = output("page", "first", &file);
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, value) in [("4", "y"), ("5", "z")] {
        let dot = marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert_eq!(dot.attribute("data-rv-drop"), Some("may"));
        assert_eq!(
            dot.attribute("data-tooltip-text").unwrap(),
            format!("If s owns a String, that String is dropped first. {value} moves into s.")
        );
    }
}

#[test]
fn certainty_and_dates_are_for_the_receipts_still_missing_here() {
    let page = draw("21/causes");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let at_s = |row| marks(&tl, "line").find(|&n| at(n, row, "s")).unwrap();
    let several = at_s("11");
    assert_eq!(
        several.attribute("data-tooltip-text"),
        Some("s may have moved on L10 or earlier, so you can’t use s.")
    );
    let sources = details(several);
    let all = sources["pieces"].as_array().unwrap();
    assert_eq!(all.len(), 4);
    for (piece, line) in all[1..].iter().zip([6, 8, 10]) {
        assert_eq!(piece[0][0], line);
    }
    assert_eq!(
        at_s("20").attribute("data-tooltip-text"),
        Some("s may be uninitialized or may have moved on L19, so you can’t use s.")
    );
    assert_eq!(
        at_s("29").attribute("data-tooltip-text"),
        Some("s moved on L26 or L28, so you can’t use s.")
    );
    for row in ["22", "31"] {
        let end = marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert!(!end.has_attribute("data-rv-drop"));
    }
}

#[test]
fn match_legs_follow_written_patterns_and_share_the_choice_across_columns() {
    let page = draw("22/order_of_arms");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "fork").count(), 2);
    assert_eq!(marks(&tl, "leg").count(), 6);
    for (name, drops) in [("x", "3"), ("y", "6")] {
        let legs = marks(&tl, "leg")
            .filter(|n| n.attribute("data-rv-label") == Some(name))
            .collect::<Vec<_>>();
        assert_eq!(legs.len(), 3);
        let mut last = 0;
        for (i, n) in legs.into_iter().enumerate() {
            assert_eq!(n.attribute("data-rv-ways").unwrap(), ["1", "2", "4"][i]);
            assert_eq!(
                n.attribute("data-tooltip-text").unwrap(),
                format!("Arm {}.", i + 1)
            );
            assert_eq!(
                details(n)["pieces"][0][0],
                json!([8 + i, 8, ([21, 23, 20][i])])
            );
            let hit = n
                .first_element_child()
                .unwrap()
                .first_element_child()
                .unwrap();
            let (end, _) = hit
                .attribute("points")
                .unwrap()
                .split_once(' ')
                .unwrap()
                .1
                .split_once(',')
                .unwrap();
            let x = end.parse::<usize>().unwrap();
            assert!(x > last);
            last = x;
        }
        let end = marks(&tl, "dot").find(|&n| at(n, "13", name)).unwrap();
        assert_eq!(end.attribute("data-rv-drop-ways"), Some(drops));
        assert_eq!(end.attribute("data-rv-drop"), Some("may"));
    }
    let tag = marks(&tl, "dot").find(|&n| at(n, "7", "a")).unwrap();
    assert_eq!(tag.attribute("data-tooltip-text"), Some("a is read here."));
    assert_eq!(tag.attribute("data-rv-ways"), Some("7"));
    let leg = marks(&tl, "line").find(|&n| at(n, "11", "a")).unwrap();
    assert_eq!(leg.attribute("data-rv-state"), Some("partial_privilege"));
}

#[test]
fn the_eight_legs_owe_one_join_and_four_actual_destructions() {
    let page = draw("22/eight");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "leg").count(), 8);
    let ring = marks(&tl, "fork").next().unwrap();
    assert_eq!(ring.attribute("data-rv-ways"), Some("ff"));
    let loss = marks(&tl, "line").find(|&n| at(n, "14", "s")).unwrap();
    assert_eq!(details(loss)["pieces"].as_array().unwrap().len(), 5);
    let exit = marks(&tl, "dot").find(|&n| at(n, "16", "s")).unwrap();
    assert_eq!(exit.attribute("data-rv-drop-ways"), Some("aa"));
}

#[test]
fn follow_an_arm_from_the_old_binding_to_the_new_one() {
    let page = draw("23/choose_one");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rings = |slot| {
        marks(&tl, "fork")
            .find(|n| n.attribute("data-rv-label") == Some(slot))
            .unwrap()
            .children()
            .map(|n| n.attribute("cy").unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(rings("x").len(), 2);
    assert_eq!(rings("x"), rings("y"));
    assert_eq!(rings("z"), &rings("x")[1..]);
    for (row, slot, ways, other) in [("6", "x", "1", "y"), ("8", "y", "2", "x")] {
        let transfer = marks(&tl, "arrow").find(|&n| at(n, row, slot)).unwrap();
        assert_eq!(transfer.attribute("data-rv-to-label"), Some("z"));
        assert_eq!(transfer.attribute("data-rv-ways"), Some(ways));
        for name in [slot, "z"] {
            let dot = marks(&tl, "dot").find(|&n| at(n, row, name)).unwrap();
            assert_eq!(dot.attribute("data-rv-ways"), Some(ways));
        }
        let survivor = marks(&tl, "dot").find(|&n| at(n, "11", other)).unwrap();
        assert_eq!(survivor.attribute("data-rv-drop-ways"), Some(ways));
    }
    let ends = marks(&tl, "leg")
        .filter(|n| n.attribute("data-rv-label") == Some("z"))
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|n| n.children().count() == 1));
}

#[test]
fn the_first_leg_of_if_let_points_to_the_pattern() {
    let page = draw("24/is_none");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let legs = marks(&tl, "leg")
        .filter(|n| n.attribute("data-rv-label") == Some("s"))
        .collect::<Vec<_>>();
    assert_eq!(legs.len(), 2);
    assert_eq!(
        legs[0].attribute("data-tooltip-text"),
        Some("The if block.")
    );
    assert_eq!(legs[0].attribute("data-rv-ways"), Some("1"));
    assert_eq!(details(legs[0])["pieces"], json!([[[5, 11, 15]]]));
    assert_eq!(legs[1].attribute("data-rv-ways"), Some("2"));
    assert_eq!(details(legs[1])["pieces"], json!([[[5, 4, 6]]]));
    let dot = marks(&tl, "dot").find(|&n| at(n, "5", "p")).unwrap();
    assert_eq!(dot.attribute("data-tooltip-text"), Some("p is read here."));
    assert_eq!(dot.attribute("data-rv-ways"), Some("3"));
    let end = marks(&tl, "dot").find(|&n| at(n, "9", "s")).unwrap();
    assert_eq!(end.attribute("data-rv-drop-ways"), Some("2"));
}

#[test]
fn the_inner_read_leaves_the_reservation_live_on_the_same_leg() {
    let page = draw("25/reserved_in_arm");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "5", "v"))
        .collect::<Vec<_>>();
    dots.sort_by_key(|&n| center(n));
    assert_eq!(dots.len(), 3);
    assert!(dots
        .iter()
        .all(|n| n.attribute("data-rv-ways") == Some("1")));
    let axis = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cx")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let x = axis(dots[0]);
    assert!(dots.iter().all(|&d| axis(d) == x));
    let owner = dots[0].attribute("data-rv-var").unwrap();
    assert!(dots
        .iter()
        .all(|d| d.attribute("data-rv-var") == Some(owner)));
    let mut rails = marks(&doc, "rail").filter(|n| {
        n.attribute("data-rv-label") == Some("v")
            && n.attribute("data-rv-var") == Some(owner)
            && n.attribute("data-rv-ways") == Some("1")
            && n.attribute("data-rv-state") == Some("partial_privilege")
    });
    for pair in dots.windows(2) {
        let (a, b) = (center(pair[0]), center(pair[1]));
        let rail = rails.next().unwrap();
        assert_eq!(rail.attribute("data-tooltip-text"), Some("The if block."));
        let points = |x: usize| format!("{x},{a} {x},{b}");
        assert!(rail.children().map(|n| n.attribute("points").unwrap()).eq([
            points(x),
            points(x - 2),
            points(x + 2)
        ]));
    }
    assert!(rails.next().is_none());
    assert!(details(dots[1])["items"][0]["fact"]["DirectAt"].is_number());
    let end = marks(&doc, "arrow").find(|&n| at(n, "5", "push")).unwrap();
    assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(end.attribute("data-rv-ways"), Some("1"));
    let fact = &details(end)["items"][0]["fact"];
    let release = fact["ReleaseAt"].as_array().unwrap();
    assert_eq!(release.len(), 2);
    assert_eq!(details(dots[0])["items"][0]["fact"]["At"], release[0]);
    let src = include_str!("25/reserved_in_arm.rs");
    assert_eq!(
        src.find("v.push").unwrap(),
        release[0].as_u64().unwrap() as usize
    );
    assert_eq!(
        src.find("push").unwrap(),
        release[1].as_u64().unwrap() as usize
    );
    assert_eq!(details(dots[2])["items"][0]["fact"], *fact);
}

#[test]
fn two_borrows_of_one_owner_after_the_join_still_have_two_sites() {
    let page = draw("25/shared_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = marks(&doc, "arrow")
        .filter(|&n| at(n, "9", "x"))
        .collect::<Vec<_>>();
    assert_eq!(arrows.len(), 2);
    assert!(arrows
        .iter()
        .all(|n| n.attribute("data-rv-ways") == Some("3")));
    let distinct = arrows
        .iter()
        .map(|&n| details(n)["items"][0]["fact"]["DirectAt"].as_u64().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(distinct.len(), 2);
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "9", "x"))
        .map(center)
        .collect::<Vec<_>>();
    dots.sort_unstable();
    assert_eq!(dots.len(), 2);
    read_only_between(&doc, "x", dots[0], dots[1]);
}

#[test]
fn two_ends_share_one_issue_and_link_the_actual_use() {
    let page = draw("26/on_skip");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let before = marks(&doc, "line").find(|&n| at(n, "4", "x")).unwrap();
    assert_eq!(before.attribute("data-tooltip-text"),Some("x is borrowed immutably by r. This borrow ends on L5 or L6. While it’s borrowed, you can only read x or borrow it immutably."));
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    for n in marks(&doc, "arrow").filter(|n| n.attribute("data-rv-event") == Some("end_borrow")) {
        let d = details(n);
        let pair = d["items"][0]["fact"]["ReleaseAt"].as_array().unwrap();
        assert_eq!(pair.len(), 2);
        ids.insert(pair[0].as_u64().unwrap());
        assert!(ends.insert(pair[1].as_u64().unwrap()));
        assert_eq!(n.attribute("data-rv-to-label"), Some("x"));
        if n.attribute("data-rv-ways") == Some("2") {
            assert!(at(n, "5", "r"));
            assert_eq!(
                n.attribute("data-tooltip-text"),
                Some("On this way r isn’t used any more, so the immutable borrow of x ends here.")
            );
            assert_eq!(
                d["pieces"],
                json!([[[5, 4, 6]], [[4, 13, 14]], [[4, 8, 9]], [[6, 13, 14]]])
            );
        } else {
            assert!(at(n, "6", "show"));
            assert_eq!(n.attribute("data-rv-ways"), Some("1"));
        }
    }
    assert_eq!((ids.len(), ends.len()), (1, 2));
}

#[test]
fn the_actual_cause_of_loss_survives_the_join() {
    for (file, row, why) in [
        ("26/left_first", "9", "x may have moved on L6"),
        (
            "26/another_borrow",
            "9",
            "x may have been borrowed mutably on L8",
        ),
        ("26/changed", "8", "x may have been borrowed mutably on L6"),
        (
            "26/two_reasons",
            "9",
            "x moved on L6 or was borrowed mutably on L8",
        ),
    ] {
        let page = draw(file);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let after = marks(&doc, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            after.attribute("data-tooltip-text").unwrap(),
            format!("{why}, so you can’t use r here.")
        );
        assert_eq!(
            after.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        assert_eq!(after.attribute("data-rv-ways"), Some("3"));
        let name = after.attribute("data-rv-var").unwrap();
        let legs = marks(&doc, "leg")
            .filter(|n| n.attribute("data-rv-var") == Some(name))
            .collect::<Vec<_>>();
        assert_eq!(legs.len(), 2);
        assert!(at(legs[0], "5", "r") && at(legs[1], "7", "r"));
        assert_eq!(legs[0].attribute("data-rv-ways"), Some("1"));
        assert_eq!(legs[1].attribute("data-rv-ways"), Some("2"));
        assert_eq!(
            details(after)["pieces"].as_array().unwrap().len(),
            if file == "26/two_reasons" { 5 } else { 4 }
        );
    }
}

#[test]
fn a_skip_returns_each_issue_once_even_with_two_names() {
    let page = draw("27/pair_of_names");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let skip = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-event") == Some("end_borrow")
                && n.attribute("data-rv-ways") == Some("2")
        })
        .collect::<Vec<_>>();
    assert_eq!(skip.len(), 3);
    let mut issues = BTreeSet::new();
    let mut starts = BTreeSet::new();
    for (i, &end) in skip.iter().enumerate() {
        let d = details(end);
        let names = if i == 2 { "q" } else { "r" };
        assert!(at(end, if i == 0 { "6" } else { "15" }, names));
        assert_eq!(end.attribute("data-rv-to-label"), Some("x"));
        let release = d["items"][0]["fact"]["ReleaseAt"].as_array().unwrap();
        assert!(issues.insert(release[0].as_u64().unwrap()));
        assert_eq!(starts.insert(release[1].as_u64().unwrap()), i < 2);
        assert_eq!(
            d["pieces"].as_array().unwrap().len(),
            if i == 0 { 6 } else { 4 }
        );
    }
    assert_eq!(
        skip[0].attribute("data-tooltip-text"),
        Some("On this way r and q aren’t used any more, so the immutable borrow of x ends here.")
    );
    let page = draw("27/read_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut skip = marks(&doc, "arrow").filter(|n| n.attribute("data-rv-ways") == Some("2"));
    let end = skip.next().unwrap();
    assert!(at(end, "6", "r") && skip.next().is_none());
    assert_eq!(end.attribute("data-tooltip-text"),Some("On this way r isn’t used any more, so this immutable borrow of x ends here, but x is still borrowed."));
}

#[test]
fn three_ends_need_three_distinct_links_even_with_a_single_date_shown() {
    let page = draw("27/one_of_three");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let before = marks(&doc, "line").find(|&n| at(n, "6", "x")).unwrap();
    assert!(before
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("This borrow ends on L10 or earlier."));
    let mut links = details(before)["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[0][0].as_u64().unwrap())
        .collect::<Vec<_>>();
    links.sort_unstable();
    assert_eq!(links, [5, 6, 6, 8, 9, 10]);
    let incoming = marks(&doc, "arrow").filter(|n| {
        n.attribute("data-rv-event") == Some("end_borrow")
            && n.attribute("data-rv-label") == Some("r")
    });
    let mut legs = vec![];
    for n in incoming {
        let d = details(n);
        let first = d["pieces"][0][0][0].as_u64().unwrap();
        legs.push((first, n.attribute("data-rv-ways").unwrap()));
        assert_eq!(d["pieces"][3][0][0], 10);
    }
    assert_eq!(legs, [(8, "1"), (9, "2")]);
}

#[test]
fn two_entrance_arrows_on_the_middle_leg_are_distinct() {
    let page = draw("27/middle_way");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-ways") == Some("2")
                && n.attribute("data-rv-event") == Some("end_borrow")
        })
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 2);
    for (i, (label, row)) in [("r", 11), ("q", 7)].into_iter().enumerate() {
        assert!(at(ends[i], "8", label));
        assert_eq!(details(ends[i])["pieces"][3][0][0], row);
        assert!(!ends[i]
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("still"));
    }
}

#[test]
fn two_alternative_ends_share_one_stem_and_keep_their_own_issues() {
    let page = draw("28/either_owner");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rows = |n| {
        details(n)["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[0][0].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    let mut stems = marks(&doc, "stem");
    let stem = stems.next().unwrap();
    assert!(stems.next().is_none());
    assert_eq!(stem.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        stem.attribute("data-tooltip-text"),
        Some("show has returned. One immutable borrow ends here.")
    );
    assert_eq!(rows(stem), [10, 10, 6, 8]);
    let tips = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
        .collect::<Vec<_>>();
    assert_eq!(tips.len(), 2);
    for (tip, (mask, row, x)) in tips.into_iter().zip([("1", 6, "a"), ("2", 8, "b")]) {
        assert_eq!(tip.attribute("data-rv-ways"), Some(mask));
        assert_eq!(
            tip.attribute("data-tooltip-text").unwrap(),
            format!("The immutable borrow of {x} ends here on this way.")
        );
        assert_eq!(rows(tip), [10, row, 10]);
    }
    let answer = |row, x| marks(&doc, "line").find(|&n| at(n, row, x)).unwrap();
    for (name, issue) in [("a", 6), ("b", 8)] {
        let first = answer("9", name);
        assert_eq!(
            first.attribute("data-tooltip-text").unwrap(),
            format!("{name} may be borrowed immutably by r, so you can’t borrow it mutably here.")
        );
        assert_eq!(rows(first), [3, 4, 10, issue]);
        assert!(!answer("10", name)
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("may be"));
    }
    for row in ["9", "10"] {
        let both = answer(row, "r");
        assert_eq!(
            both.attribute("data-tooltip-text"),
            Some("r is an immutable reference to a or b.")
        );
        assert_eq!(rows(both), [4, 3, 3, 6, 8]);
    }
}

#[test]
fn two_issuing_places_do_not_imply_two_different_owners() {
    let page = draw("28/same_address");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "stem").count(), 2);
    for (line, name) in [("9", "a"), ("14", "b")] {
        let read = marks(&doc, "line").find(|&n| at(n, line, name)).unwrap();
        let word = read.attribute("data-tooltip-text").unwrap();
        assert!(!word.contains("may") && word.contains("borrowed"));
        assert_eq!(details(read)["pieces"].as_array().unwrap().len(), 5);
        let addr = marks(&doc, "line").find(|&n| at(n, line, "r")).unwrap();
        assert!(!addr
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(" or "));
        assert_eq!(details(addr)["pieces"].as_array().unwrap().len(), 4);
    }
    let page = draw("27/read_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "stem").count(), 0);
}

#[test]
fn partly_missing_and_partly_borrowed_has_both_reasons() {
    let page = draw("28/other_owner");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, moved, borrow) in [("a", 9, 6), ("b", 7, 10)] {
        let possible = marks(&doc, "line").find(|&n| at(n, "11", name)).unwrap();
        assert_eq!(possible.attribute("data-tooltip-text").unwrap(),format!("{name} may have moved on L{moved}, so you can’t use {name} here. On the other way {name} is borrowed immutably by r, so you can’t assign to {name} either."));
        let d = details(possible);
        assert_eq!(d["pieces"][3][0][0], borrow);
        assert_eq!(d["pieces"][4][0][0], moved);
        let after = marks(&doc, "line").find(|&n| at(n, "12", name)).unwrap();
        let t = after.attribute("data-tooltip-text").unwrap();
        assert!(t.contains("may have moved") && !t.contains("borrowed"));
    }
}

#[test]
fn a_result_column_gets_one_supply_per_arm_and_one_common_use() {
    for (file, row, mask) in [("replace_a_value", "7", "2"), ("close_a_local", "8", "1")] {
        let page = draw(&format!("29/{file}"));
        let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let name = "if result";
        let header = marks(&d, "header")
            .find(|n| n.attribute("data-rv-label") == Some(name))
            .unwrap();
        assert_eq!(
            header.attribute("data-tooltip-text"),
            Some(
                "s can still have a value here, so the result of the `if` has a column of its own."
            )
        );
        assert_eq!(
            details(header)["pieces"],
            json!([[[3, 4, 5]], [[3, 8, 10]]])
        );
        assert_eq!(header.attribute("data-rv-label"), Some(name));
        let result = header.attribute("data-rv-var");
        let dots = marks(&d, "dot")
            .filter(|n| n.attribute("data-rv-var") == result)
            .collect::<Vec<_>>();
        assert_eq!(dots.len(), 3);
        assert_eq!(
            dots.iter()
                .map(|n| n.attribute("data-rv-ways").unwrap())
                .collect::<Vec<_>>(),
            ["1", "2", "3"]
        );
        let keyword = [3, 8, 10];
        for dot in &dots {
            assert_eq!(details(*dot)["pieces"][1], json!([keyword]));
            assert!(!dot.has_attribute("data-rv-drop"));
        }
        let join = marks(&d, "fork")
            .find(|n| n.attribute("data-rv-var") == result)
            .unwrap();
        let [base]: [_; 1] = join
            .children()
            .filter(|n| n.has_tag_name("circle"))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let y = |n: Node<'_, '_>| n.attribute("cy").unwrap().parse::<usize>().unwrap();
        for (i, dot) in dots.iter().enumerate() {
            assert_eq!(y(dot.first_element_child().unwrap()) < y(base), i < 2);
        }
        let write = marks(&d, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert_eq!(write.attribute("data-rv-drop"), Some("may"));
        assert_eq!(write.attribute("data-rv-drop-ways"), Some(mask));
        assert_eq!(write.attribute("data-tooltip-text"),Some("If s still owns a String, that String is dropped first. Then the result moves into s."));
        assert_eq!(
            marks(&d, "arrow")
                .filter(|n| n.attribute("data-rv-to") == result)
                .count(),
            2
        );
        assert_eq!(
            marks(&d, "arrow")
                .filter(|n| n.attribute("data-rv-var") == result)
                .count(),
            1
        );
        assert!(marks(&d, "line").all(|n| n.attribute("data-rv-var") != result));
    }
}

#[test]
fn the_assignment_line_remembers_whether_the_place_ever_held_a_value() {
    let page = draw("29/may_have_one");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let write = marks(&d, "dot").find(|&n| at(n, "9", "s")).unwrap();
    assert_eq!(write.attribute("data-rv-ways"), Some("f"));
    assert_eq!(write.attribute("data-rv-drop-ways"), Some("3"));
    assert_eq!(
        write.attribute("data-tooltip-text"),
        Some("If s owns a String, that String is dropped first. Then the result moves into s.")
    );
}

#[test]
fn a_computed_result_does_not_claim_a_move_from_an_integer() {
    let page = draw("29/replace_number");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&d, "dot").any(|n| at(n, "4", "if result")
        && n.attribute("data-tooltip-text") == Some("This arm supplies an i32.")));
    assert!(marks(&d, "dot").any(|n| at(n, "7", "i")
        && n.attribute("data-tooltip-text")
            == Some("The value of the if expression is assigned to i.")));
    assert!(marks(&d, "dot").any(|n| at(n, "13", "x")
        && n.attribute("data-tooltip-text")
            == Some("The value of the match expression is assigned to x.")));
    assert!(marks(&d, "dot").all(|n| !n.has_attribute("data-rv-drop")));
}

#[test]
fn an_empty_name_can_share_a_column_with_the_waiting_result() {
    let page = draw("29/first_receipt");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&d, "temporary").count(), 0);
    assert!(
        marks(&d, "header").all(|n| details(n)["items"][0]["fact"].get("ResultColumn").is_none())
    );
    let dot = |row, s| marks(&d, "dot").find(|&n| at(n, row, s)).unwrap();
    let label = |n: Node<'_, '_>| n.attribute("data-tooltip-text").unwrap().to_owned();
    let y = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let direct = dot("5", "s");
    assert_eq!(label(direct), "t moves into s.");
    assert!(y(direct) < y(dot("6", "b")));
    let pending = dot("15", "s");
    assert_eq!(
        label(pending),
        "t moves into the result of the if expression."
    );
    assert_eq!(
        pending.first_element_child().unwrap().attribute("fill"),
        Some("var(--rv-arrow)")
    );
    let write = dot("18", "s");
    assert_eq!(label(write), "The value of the if expression moves into s.");
    assert!(y(pending) < y(dot("16", "b")) && y(dot("16", "b")) < y(write));
    assert_eq!(write.attribute("data-rv-ways"), Some("3"));
    assert!(marks(&d, "arrow").all(|n| !at(n, "18", "s")));
    assert!(
        marks(&d, "leg").any(|n| n.attribute("data-rv-label") == Some("s")
            && n.children()
                .any(|l| l.attribute("data-rv-state") == Some("result")
                    && l.attribute("stroke") == Some("var(--rv-arrow)")))
    );
}

#[test]
fn look_for_an_old_value_throughout_the_expression() {
    let page = draw("29/vacant_again");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let [header]: [_; 1] = marks(&d, "header")
        .filter(|n| n.attribute("data-rv-label") == Some("if result"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(
        header.attribute("data-tooltip-text"),
        Some("s can have a value here, so the result of the `if` has a column of its own.")
    );
    assert_eq!(
        details(header)["pieces"],
        json!([[[9, 4, 5]], [[9, 8, 10]], [[10, 8, 9]]])
    );
    assert!(marks(&d, "dot").all(|n| !at(n, "4", "if result")));
    assert!(marks(&d, "dot").any(|n| at(n, "11", "if result")));
    let install = marks(&d, "dot").find(|&n| at(n, "14", "s")).unwrap();
    assert_eq!(install.attribute("data-rv-drop-ways"), Some("1"));
    assert_eq!(
        install.attribute("data-tooltip-text"),
        Some("If s owns a String, that String is dropped first. Then the result moves into s.")
    );
}

#[test]
fn an_earlier_last_read_needs_a_qualification() {
    let p = draw("29/last_on_a_leg");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, qualifier) in [("5", "On this way "), ("14", "On this way "), ("16", "")] {
        let arrow = marks(&d, "arrow")
            .find(|&n| at(n, row, "r") && n.attribute("data-rv-event") == Some("end_borrow"))
            .unwrap();
        assert_eq!(
            arrow.attribute("data-tooltip-text").unwrap(),
            format!(
                "{qualifier}r isn’t used after L{row}, so this immutable borrow of x ends here."
            )
        );
    }
}

#[test]
fn one_description_keeps_both_mutable_borrow_sites() {
    for (example, row, phrase, count) in [
        ("one_verb", "4", "was borrowed mutably on L4", 5),
        ("one_verb", "13", "was borrowed mutably on L10 or L12", 5),
        (
            "may_change",
            "9",
            "may have been borrowed mutably on L5 or L7 or moved on L6",
            6,
        ),
    ] {
        let p = draw(&format!("29/{example}"));
        let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let line = marks(&d, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            line.attribute("data-tooltip-text").unwrap(),
            format!("x {phrase}, so you can’t use r here.")
        );
        assert_eq!(details(line)["pieces"].as_array().unwrap().len(), count);
    }
}

#[test]
fn follow_a_copy_all_the_way_to_the_address() {
    let p = draw("29/where_q_came_from");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let sources = |line| {
        let mark = marks(&d, "line").find(|&n| at(n, line, "x")).unwrap();
        let mut links = details(mark)["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0][0].as_u64().unwrap(), p[0][1].as_u64().unwrap()))
            .collect::<Vec<_>>();
        links.sort_unstable();
        links
    };
    assert_eq!(
        sources("4"),
        [(2, 19), (3, 8), (3, 13), (4, 8), (4, 12), (5, 4), (6, 8)]
    );
    assert_eq!(
        sources("12"),
        [(10, 18), (12, 8), (12, 13), (13, 4), (14, 8)]
    );
    let p = draw("29/waiting_copy");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let held = marks(&d, "line").find(|&n| at(n, "7", "x")).unwrap();
    let links = details(held);
    for row in 3..=5 {
        assert_eq!(
            links["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p[0][0] == row)
                .count(),
            2
        );
    }
}

#[test]
fn omitted_choices_name_the_missing_form_and_only_its_functions() {
    let p = draw("29/in_an_argument");
    assert_eq!(
        p["notes"],
        json!([
            "Not drawn, because an `if` supplies an argument to a call that takes a reference: `waiting`, `choose`.",
            "Not drawn, because a `match` supplies an argument to a call that takes a reference: `number`."
        ])
    );
    let p = draw("29/two_places");
    assert_eq!(p["notes"],json!([
        "Not drawn, because a reference can get its value from two places: `choose`, `later`, `change`."
    ]));
}

#[test]
fn a_reference_can_be_lost_at_an_installation_with_no_drop() {
    let p = draw("29/flip");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|d| d["drawn"] == true));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "fork").all(|n| n.attribute("data-rv-label") != Some("r")));
    let dest = marks(&doc, "dot").find(|&n| at(n, "12", "c")).unwrap();
    assert!(!dest.has_attribute("data-rv-drop"));
    let old = marks(&doc, "line").find(|&n| at(n, "12", "r")).unwrap();
    assert_eq!(old.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        old.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    assert!(old
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("c was reassigned on L8"));
    assert_eq!(details(old)["pieces"][3], json!([[8, 4, 5]]));
    for example in [
        "count_again",
        "ticket_back",
        "which_assignment",
        "when_s_changes",
    ] {
        let p = draw(&format!("29/{example}"));
        assert!(p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["drawn"] == true));
    }
}

#[test]
fn the_cause_names_the_left_side_even_when_the_dot_is_on_a_later_row() {
    let p = draw("29/two_rows");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (after, operation, slot, anchor) in [
        ("7", "6", "x", json!([5, 8, 9])),
        ("13", "13", "n", json!([12, 4, 5])),
    ] {
        let lost = marks(&d, "line").find(|&n| at(n, after, "r")).unwrap();
        assert_eq!(details(lost)["pieces"][3][0], anchor);
        let expected = format!("reassigned on L{}", anchor[0]);
        assert!(lost
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(&expected));
        let dots = marks(&d, "dot")
            .filter(|&n| at(n, operation, slot))
            .collect::<Vec<_>>();
        assert_eq!(dots.len(), if slot == "x" { 2 } else { 1 });
        let dot = *dots.last().unwrap();
        assert_eq!(details(dot)["pieces"][usize::from(slot == "n")][0], anchor);
        assert_eq!(dot.has_attribute("data-rv-drop"), slot == "x");
    }
}

#[test]
fn the_reservation_explains_the_older_borrow_and_links_its_last_use() {
    let p = draw("29/until_its_turn");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for kind in ["dot", "arrow"] {
        let mark = marks(&d, kind)
            .find(|&n| {
                at(n, "7", "v")
                    && n.attribute("data-tooltip-text")
                        .unwrap()
                        .starts_with("push reserves")
            })
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"),Some("push reserves a mutable borrow of v. That’s allowed while r borrows v, because push only uses v after r’s last use."));
        let links = &details(mark)["pieces"];
        assert_eq!(
            links,
            &json!([
                [[7, 8, 9]],
                [[7, 10, 14]],
                [[7, 20, 21]],
                [[7, 15, 19]],
                [[5, 13, 14]],
                [[5, 8, 9]]
            ])
        );
    }
    let p = draw("29/two_waiting");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut found = 0;
    for m in marks(&d, "arrow").filter(|n| {
        n.attribute("data-tooltip-text")
            .unwrap()
            .contains("while r and q borrow v")
    }) {
        assert!(m
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("after their last uses"));
        found += 1;
    }
    assert_eq!(found, 2);
}

#[test]
fn a_grey_heading_explains_occupancy_while_a_triangle_tells_of_a_drop() {
    let p = draw("29/a_column_for_the_result");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let heads = marks(&d, "header")
        .filter(|n| {
            details(*n)["items"][0]["fact"]
                .get("ResultColumn")
                .is_some()
        })
        .collect::<Vec<_>>();
    assert_eq!(heads.len(), 3);
    for (i, (keyword, start, row, mask)) in [
        ("if", 3, "3", None),
        ("if", 7, "12", Some("1")),
        ("match", 16, "19", Some("3")),
    ]
    .into_iter()
    .enumerate()
    {
        let h = heads[i];
        let why=format!("s can still have a value here, so the result of the `{keyword}` has a column of its own.");
        assert_eq!(h.attribute("data-tooltip-text"), Some(why.as_str()));
        assert_eq!(
            details(h)["pieces"],
            json!([[[start, 4, 5]], [[start, 8, 8 + keyword.len()]]])
        );
        let s = marks(&d, "dot")
            .filter(|&n| at(n, row, "s"))
            .last()
            .unwrap();
        assert_eq!(s.attribute("data-rv-drop-ways"), mask);
        let words = details(s);
        let items = words["items"].as_array().unwrap();
        assert_eq!(items.len(), 1 + usize::from(mask.is_some()));
        if let Some(mask) = mask {
            assert_eq!(items[0]["fact"]["Prior"], items[1]["fact"]["At"]);
            assert_eq!(items[0]["pieces"], json!([1]));
            assert_eq!(items[1]["pieces"], json!([1, 2]));
            assert_eq!(
                items[0]["text"],
                if mask == "1" {
                    "If s still owns a String, that String is dropped first."
                } else {
                    "The old String of s is dropped."
                }
            );
            assert_eq!(items[1]["text"], "Then the result moves into s.");
        } else {
            assert_eq!(
                items[0]["text"],
                "The value of the if expression moves into s."
            );
        }
    }
    let p = draw("29/starts_empty");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let [result]: [_; 1] = marks(&d, "header")
        .filter(|n| n.attribute("data-rv-label") == Some("if result"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(
        details(result)["pieces"],
        json!([[[4, 4, 5]], [[4, 8, 10]], [[5, 8, 9]], [[8, 8, 9]]])
    );
    assert!(result
        .attribute("data-tooltip-text")
        .unwrap()
        .starts_with("s can have"));
}

#[test]
fn the_notice_distinguishes_a_field_pattern_from_a_binding() {
    let p = draw("29/with_a_field");
    assert_eq!(p["notes"],json!([
        "Not drawn, because this version doesn’t show patterns that bind a name: `read`.",
        "Not drawn, because this version doesn’t show patterns with fields, such as `Some(_)`: `some`, `choose`."
    ]));
    assert_eq!(p["inventory"][1]["drawn"], true);
}

#[test]
fn four_operands_for_the_same_call_on_one_row_keep_their_own_support() {
    let p = draw("30/one_row_arguments");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, word) in [
        ("5", "This arm supplies a u8 to two."),
        ("9", "n is copied into two."),
    ] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, row, "two"))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), 4);
        let mut sites = BTreeSet::new();
        let mut calls = BTreeSet::new();
        for (s, ways) in signs.iter().zip(["3", "c", "5", "a"]) {
            assert_eq!(s.attribute("data-rv-ways"), Some(ways));
            assert_eq!(s.attribute("data-tooltip-text"), Some(word));
            let d = details(*s);
            assert_eq!(d["pieces"].as_array().unwrap().len(), 2);
            calls.insert(d["pieces"][1].to_string());
            assert!(sites.insert(d["pieces"][0].to_string()));
        }
        assert_eq!(calls.len(), 1);
    }
    assert_eq!(marks(&doc, "temporary").count(), 0);
}

#[test]
fn chosen_arguments_link_both_the_use_and_the_callee() {
    let p = draw("30/take_a_choice");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, ways) in [("6", "x", "1"), ("8", "y", "2")] {
        let sign = marks(&doc, "fn").find(|&n| at(n, row, "take")).unwrap();
        let arrow = marks(&doc, "arrow").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(details(sign), details(arrow));
        assert_eq!(sign.attribute("data-rv-ways"), Some(ways));
        assert_eq!(details(sign)["pieces"][1], json!([[5, 4, 8]]));
    }
    assert_eq!(marks(&doc, "temporary").count(), 0);
}

#[test]
fn a_waiting_argument_does_not_occupy_its_previous_name() {
    let p = draw("30/refill_argument");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let write = marks(&doc, "dot").find(|&n| at(n, "8", "s")).unwrap();
    assert_eq!(write.attribute("data-rv-ways"), Some("3"));
    assert_eq!(write.attribute("data-rv-drop-ways"), Some("2"));
    let p = draw("30/earlier_input");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "temporary").count(), 0);
    assert!(doc
        .descendants()
        .any(|n| n.attribute("data-rv-state") == Some("result")
            && n.attribute("data-rv-label") == Some("s")));
}

#[test]
fn both_arms_give_their_address_to_one_occurrence_of_r() {
    let page = draw("31/first_pointer");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let supplying = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-to-label") == Some("r"))
        .collect::<Vec<_>>();
    assert_eq!(supplying.len(), 2);
    for (n, (leg, owner, row)) in supplying.into_iter().zip([("1", "a", 6), ("2", "b", 8)]) {
        assert_eq!(n.attribute("data-rv-event"), Some("borrow"));
        assert_eq!(n.attribute("data-rv-ways"), Some(leg));
        assert_eq!(n.attribute("data-rv-label"), Some(owner));
        assert_eq!(details(n)["pieces"], json!([[[row, 9, 10]], [[5, 4, 5]]]));
    }
    let holder = marks(&doc, "fork")
        .find(|n| n.attribute("data-rv-label") == Some("r"))
        .unwrap();
    assert_eq!(holder.children().filter(|n| n.is_element()).count(), 2);
    let visits = marks(&doc, "line")
        .filter(|n| n.attribute("data-rv-label") == Some("r"))
        .map(|n| {
            (
                n.attribute("data-rv-line").unwrap(),
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-rv-state").unwrap(),
            )
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        visits,
        std::collections::BTreeSet::from([
            ("4", "3", "full_privilege_uninit"),
            ("5", "1", "full_privilege_uninit"),
            ("7", "2", "full_privilege_uninit"),
            ("9", "3", "partial_privilege"),
            ("10", "3", "partial_privilege"),
        ])
    );
    assert_eq!(marks(&doc, "stem").count(), 1);
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
            .count(),
        2
    );
}

#[test]
fn the_temporary_has_only_the_rings_it_reaches() {
    for (example, test, ends) in [
        ("two_endings", "if let", vec![("8", "1"), ("8", "2")]),
        ("one_ending", "match", vec![("11", "3")]),
    ] {
        let p = draw(&format!("32/{example}"));
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let temp = |n: &Node<'_, '_>| n.attribute("data-rv-label") == Some("get result");
        let headers = marks(&doc, "header").filter(temp).collect::<Vec<_>>();
        assert_eq!(headers.len(), 1);
        assert_eq!(
            details(headers[0])["items"][0]["text"],
            format!("The result of get is a temporary. The {test} tests this value.")
        );
        let incoming = marks(&doc, "arrow")
            .find(|n| n.attribute("data-rv-to-label") == Some("get result"))
            .unwrap();
        assert!(at(incoming, "6", "get"));
        assert_eq!(
            details(incoming)["items"][0]["text"],
            format!("get returns an Option<String>. The {test} checks its variant.")
        );
        assert_eq!(details(incoming)["pieces"].as_array().unwrap().len(), 2);
        let rings = marks(&doc, "fork")
            .filter(temp)
            .map(|g| g.children().count())
            .collect::<Vec<_>>();
        let slopes = marks(&doc, "leg")
            .filter(temp)
            .map(|g| g.children().count())
            .collect::<Vec<_>>();
        if test == "if let" {
            assert_eq!(rings, [1]);
            assert_eq!(slopes, [1, 1]);
        } else {
            assert!(rings.is_empty() && slopes.is_empty());
        }
        assert!(marks(&doc, "fork")
            .any(|n| n.attribute("data-rv-label") == Some("t") && n.children().count() == 2));
        let drops = marks(&doc, "dot")
            .filter(temp)
            .filter(|n| n.has_attribute("data-rv-drop"))
            .collect::<Vec<_>>();
        assert_eq!(drops.len(), ends.len());
        let mut keys = BTreeSet::new();
        for (n, (row, ways)) in drops.iter().zip(ends) {
            let d = details(*n);
            assert!(keys.insert(d["items"][0]["fact"].to_string()));
            assert_eq!(d["pieces"][0], details(incoming)["pieces"][0]);
            assert_eq!(
                d["items"][0]["text"],
                "The temporary holding the result of get is dropped here."
            );
            assert_eq!(n.attribute("data-rv-line"), Some(row));
            assert_eq!(n.attribute("data-rv-drop"), Some("true"));
            assert_eq!(n.attribute("data-rv-drop-ways"), Some(ways));
            assert_eq!(n.attribute("data-rv-ways"), Some(ways));
        }
    }
}

#[test]
fn inner_and_outer_temporaries_have_separate_columns() {
    let p = draw("32/two_temporaries");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let labels = marks(&doc, "header")
        .filter(|n| !details(*n)["items"][0]["fact"]["TestColumn"].is_null())
        .map(|n| n.attribute("data-rv-label").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["get result", "get result₂"]);
    for (label, line, ways) in [("get result", "11", "7"), ("get result₂", "9", "3")] {
        let drop = marks(&doc, "dot").find(|&n| at(n, line, label)).unwrap();
        assert_eq!(drop.attribute("data-rv-drop-ways"), Some(ways));
    }
}

#[test]
fn one_sign_for_a_call_with_only_a_discriminant_test() {
    let p = draw("32/just_the_variant");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "header").count(), 0);
    for (name, line, text) in [
        (
            "today",
            "7",
            "today returns a Shift. The match checks its variant.",
        ),
        (
            "number",
            "14",
            "number returns an Option<u8>. The if let checks its variant.",
        ),
    ] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, line, name))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), 1);
        let d = details(signs[0]);
        assert_eq!(d["items"][0]["text"], text);
        assert_eq!(d["pieces"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn a_lone_wildcard_links_the_name_and_the_pattern_and_needs_no_fork() {
    let p = draw("33/through_a_group");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let a = marks(&doc, "dot").find(|&n| at(n, "6", "a")).unwrap();
    assert_eq!(details(a)["pieces"], json!([[[6, 8, 9]], [[8, 9, 10]]]));
    assert_eq!(
        a.attribute("data-tooltip-text"),
        Some("This pattern doesn’t read a.")
    );
    assert_eq!(marks(&doc, "fork").count(), 1);
    let p = draw("33/already_gone");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = marks(&doc, "dot")
        .filter(|n| n.attribute("data-tooltip-text") == Some("This pattern doesn’t read s."))
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 3);
    assert_eq!(dots[1].attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(dots[1])["pieces"],
        json!([[[13, 10, 11]], [[14, 8, 9]]])
    );
    assert_eq!(marks(&doc, "leg").count(), 2);
    let triangle = marks(&doc, "dot").find(|&n| at(n, "16", "s")).unwrap();
    assert_eq!(triangle.attribute("data-rv-drop-ways"), Some("2"));
}

#[test]
fn the_mention_of_a_pointer_can_be_the_end_of_a_borrow() {
    let p = draw("33/still_needed");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 3);
    for line in ["6", "13"] {
        let on = |n: Node<'_, '_>| at(n, line, "r");
        let dot = marks(&doc, "dot")
            .find(|&n| {
                on(n)
                    && n.attribute("data-tooltip-text")
                        .unwrap()
                        .contains("The reference still has to be valid here.")
            })
            .unwrap();
        let end = ends.iter().copied().find(|&n| on(n)).unwrap();
        assert_eq!(details(end)["pieces"][0], details(dot)["pieces"][0]);
    }
}

#[test]
fn the_result_can_carry_the_only_join() {
    for (example, label, rings, count) in [
        ("34/one_join", "n", 1, 2),
        ("34/one_join", "if result", 1, 2),
        ("34/join_twice", "n", 2, 4),
        ("34/eight_values", "n", 1, 8),
        ("34/shared_height", "s", 2, 4),
        ("29/flip", "if result", 1, 2),
        ("23/choose_one", "z", 1, 2),
    ] {
        let p = draw(example);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        assert!(
            !doc.descendants()
                .any(|n| n.has_attribute("data-rv-control")),
            "{example}"
        );
        let selected = |n: &Node| n.attribute("data-rv-label") == Some(label);
        let joins = marks(&doc, "fork")
            .filter(selected)
            .map(|n| n.children().count())
            .collect::<Vec<_>>();
        assert_eq!(joins, vec![1; rings], "{example} {label}");
        let legs = marks(&doc, "leg").filter(selected).collect::<Vec<_>>();
        assert_eq!(legs.len(), count);
        for leg in legs {
            assert_eq!(leg.children().count(), 1);
            // Each grey result has one stroke. An immutable name
            // has two. Their two short vertical ends are on
            // opposite sides, so read the common height from both.
            let mut strokes: Vec<_> = leg
                .descendants()
                .filter(|n| n.has_tag_name("polyline") && n.attribute("class") != Some("hit"))
                .map(|line| {
                    line.attribute("points")
                        .unwrap()
                        .split_whitespace()
                        .map(|p| p.split_once(',').unwrap().1.parse::<usize>().unwrap())
                        .collect::<Vec<_>>()
                })
                .collect();
            let start = strokes.iter().map(|line| line[0]).max().unwrap();
            let end = start + 16 + 36 * if count == 8 { 5 } else { 0 };
            if label == "if result" {
                assert_eq!(strokes, [vec![start, end]]);
            } else {
                strokes.sort();
                assert_eq!(
                    strokes,
                    [
                        vec![start - 2, end - 2, end],
                        vec![start, start + 2, end + 2],
                    ]
                );
            }
        }
    }
}

#[test]
fn bare_forks_belong_to_choices_without_a_join_and_the_paths_between_them() {
    for (example, bare, others) in [
        ("34/one_join", 0, 2),
        ("34/no_new_value", 1, 2),
        ("34/middle_choice", 4, 2),
        ("34/only_a_test", 2, 1),
        ("34/short_calculation", 0, 5),
    ] {
        let p = draw(example);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let plain = marks(&doc, "fork")
            .filter(|n| n.has_attribute("data-rv-control"))
            .collect::<Vec<_>>();
        assert_eq!(plain.len(), bare, "{example}");
        assert_eq!(marks(&doc, "fork").count(), bare + others, "{example}");
        for fork in plain {
            assert_eq!(fork.children().count(), 2);
            if example == "34/no_new_value" {
                // Only the inner if is bare.
                assert_eq!(fork.attribute("data-rv-ways"), Some("3"));
            }
        }
    }
}
