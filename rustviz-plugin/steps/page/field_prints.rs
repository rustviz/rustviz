//! One owner, separate addresses. Check the identity at the
//! field, the full duration and what survives the return.
use super::super::{checked, ledger};
use super::*;

#[test]
fn two_addresses_and_a_second_use_are_three_loans() {
    let rows = checked("60/field_prints");
    assert_eq!(
        ledger(&rows),
        [
            ("show", "Inside"),
            ("point", "Inside"),
            ("survives", "Inside"),
            ("replaces", "Inside"),
            ("expires", "Inside")
        ]
    );
    let h = &rows[0]["values"]["Ok"];
    let events = h["events"].as_array().unwrap();
    let selected: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| e["op"] == "Borrow")
        .collect();
    assert_eq!(selected.len(), 3);
    let ends = h["shared"]["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    for ((i, e), (name, pos)) in selected.iter().zip([("name", 0), ("age", 1), ("name", 0)]) {
        assert_eq!(e["source"]["slot"], 0);
        assert_eq!(e["receipt"], 0);
        assert_eq!(e["field"]["index"], pos);
        assert_eq!(e["field"]["spelling"], name);
        let end = ends.iter().find(|t| t["issue"] == *i).unwrap();
        let complete = end["after"].as_u64().unwrap() as usize;
        assert_eq!(events[complete]["op"], "Complete");
        assert!(events[complete + 1]["args"]
            .as_array()
            .unwrap()
            .contains(&json!({"From":i})));
    }
    assert_ne!(
        selected[0].1["field"]["definition"],
        selected[1].1["field"]["definition"]
    );
    assert_eq!(
        selected[0].1["field"]["definition"],
        selected[2].1["field"]["definition"]
    );
    assert_eq!(rows[0]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 1);
}

#[test]
fn a_name_and_a_link_belong_to_the_same_borrow() {
    let p = draw("60/field_prints");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut arrows = marks(&doc, "arrow").filter(|&n| at(n, "9", "user"));
    for (subject, a, b, c, d) in [("user.name", 25, 29, 30, 34), ("user.age", 36, 40, 41, 44)] {
        let arrow = arrows.next().unwrap();
        assert_eq!(arrow.last_element_child().unwrap().text(), Some(subject));
        let v = details(arrow);
        assert_eq!(v["pieces"], json!([[[9, a, b]], [[9, c, d]], [[9, 4, 12]]]));
        assert!(v["items"][0]["fact"]["Direct"].is_array());
        assert_eq!(
            v["items"][0]["text"],
            format!("println! borrows {subject} immutably until it returns.")
        );
        assert!(marks(&doc, "dot").any(|n| at(n, "9", "user") && details(n) == v));
    }
    assert!(arrows.next().is_none());
    let still = marks(&doc, "arrow").find(|&n| at(n, "24", "user")).unwrap();
    assert_eq!(still.attribute("data-tooltip-text"),Some("println! borrows user.name immutably until it returns. After that, user is still borrowed."));
    let loss = marks(&doc, "line")
        .find(|n| {
            n.attribute("data-tooltip-text").is_some_and(|s| {
                s.starts_with("user.name was borrowed immutably by the call that ended on L40,")
            })
        })
        .unwrap();
    let l = details(loss);
    let parts = l["pieces"].as_array().unwrap();
    assert!(parts.contains(&json!([[38, 8, 12]])) && parts.contains(&json!([[39, 13, 17]])));
}

#[test]
fn spelling_order_counts_and_shadowing_survive_the_format_expansion() {
    let p = draw("60/field_inputs");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let words: Vec<_> = marks(&doc, "arrow")
        .filter_map(|a| a.children().find(|n| n.has_tag_name("text"))?.text())
        .collect();
    assert_eq!(
        words,
        [
            "p.café",
            "p.r#type",
            "p.r#type",
            "p.width",
            "p.café",
            "p.café",
            "p.café",
            "p₁.café",
            "p₂.café",
            "p.café",
            "c.n"
        ]
    );
    assert!(
        marks(&doc, "arrow").any(|a| a.attribute("data-tooltip-text")
            == Some(
                "format! borrows c.n immutably until it returns. After that, c is still borrowed."
            ))
    );
}

#[test]
fn every_exclusion_here_has_its_own_written_witness() {
    let rows = checked("60/field_limits");
    for r in &rows {
        let why = match r["name"].as_str().unwrap() {
            "before" | "after" | "make" | "size" | "take" | "lend" | "write" | "earlier"
            | "method" | "lend_mut" | "nested" | "number" => {
                assert_eq!(r["decision"], "Inside");
                continue;
            }
            "through" => {
                assert_eq!(r["decision"], "Inside");
                let operand = &r["values"]["Ok"]["events"][1];
                assert_eq!(operand["mode"], "Share");
                assert_eq!(operand["field"]["spelling"], "y");
                continue;
            }
            "unpack" => {
                assert_eq!(r["decision"], "Inside");
                let operand = &r["values"]["Ok"]["events"][1];
                assert_eq!(operand["mode"], "Copy");
                assert_eq!(operand["field"]["spelling"], "x");
                assert_eq!(operand["source"]["receiver"], operand["field"]["token"]);
                continue;
            }
            "update" => "Update",
            "holds" => "Reference",
            "temporary" => "Temporary",
            "packet" => "Packed",
            n => panic!("unexpected function {n}"),
        };
        assert_eq!(
            r["written"]["Err"]["reason"],
            json!({"FieldUse":why}),
            "{}",
            r["name"]
        );
        assert_eq!(r["decision"], "Outside");
    }
    let p = draw("60/field_limits");
    assert_eq!(
        p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["drawn"] == true)
            .count(),
        14
    );
}

#[test]
fn the_field_name_limit_keeps_the_neighbor_and_ignores_trivia() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("labels.rs");
    let field = "x".repeat(510);
    let code = format!(
        r#"struct S {{ {field}: i32 }}
fn short(p:S){{ println!("{{}}",p /* this is not in the name */ . {field}); }}
fn long(pp:S){{ println!("{{}}",pp.{field}); }}
fn after(p:S){{ let q=p; }}"#
    );
    std::fs::write(&path, code).unwrap();
    let v = output("page", "labels", &path);
    let inv = v["inventory"].as_array().unwrap();
    assert_eq!(inv.len(), 3);
    assert_eq!(inv[0]["drawn"], true);
    assert_eq!(inv[1]["notice"], "TooLong");
    assert_eq!(inv[1]["measured"], 513);
    assert_eq!(inv[1]["limit"], 512);
    assert_eq!(inv[2]["drawn"], true);
}

#[test]
fn the_declaration_inventory_has_its_own_limit() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("budget.rs");
    let fields = (0..200)
        .map(|i| format!("word{i}: u32,"))
        .collect::<String>();
    let code =
        format!("struct Record {{{fields}}}\nfn large(p: Record) {{}}\nfn next(i: u32) {{}}");
    std::fs::write(&path, code).unwrap();
    let v = output("page", "budget", &path);
    let inv = v["inventory"].as_array().unwrap();
    assert_eq!(inv.len(), 2);
    assert_eq!(inv[0]["notice"], "TooLong");
    assert_eq!(inv[0]["measured"], 4114);
    assert_eq!(inv[0]["limit"], 4096);
    assert_eq!(inv[1]["drawn"], true);
}
