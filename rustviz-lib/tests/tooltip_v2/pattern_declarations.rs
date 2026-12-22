//! A bare formatting call can share the entire lifetime of a binding
//! with its definition. Identical spellings in two arms remain distinct.
use super::{Document, render_panels, replay};
use serde_json::{Value, json};

const SIZE: &str = r#"enum Size {
    Metres(u32),
    Feet(u32),
}

fn main() {
    let size = Size::Feet(6);
    match &size {
        Size::Metres(n) => println!("{n} m"),
        Size::Feet(n) => println!("{n} ft"),
    }
}
"#;

#[test]
fn same_name_in_two_borrowed_arms_keeps_both_groups() {
    let dir = tempfile::tempdir().unwrap();
    let (output, log) = render_panels(dir.path(), "two_declared_arms", SIZE, false);
    assert!(output.get("warnings").is_none(), "{:?}", output["warnings"]);
    let svg = output["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(svg).unwrap();
    let rows = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, svg, rows, rows), Ok(()));

    // Start at the physical dot on each source row, before consulting
    // the certificates. Both references must be explained, in order.
    let mut notes = Vec::new();
    let mut groups = Vec::new();
    for (line, variant, other) in [("9", "Metres", "Feet"), ("10", "Feet", "Metres")] {
        let mut matches = doc.descendants().filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-line") == Some(line)
                && n.attribute(replay::TEXT).is_some_and(|s| s.contains("n holds an immutable reference"))
        });
        let dot = matches.next().unwrap_or_else(|| panic!("missing n on L{line}"));
        assert!(matches.next().is_none());
        assert!(dot.attribute("class").unwrap().split_whitespace().any(|v| v == "tooltip-trigger"));
        for (attr, note) in [
            (replay::TEXT, format!("n was declared on L{line}.")),
            (replay::BRIEF, format!("n from L{line}.")),
        ] {
            let words = dot.attribute(attr).unwrap();
            let mut rest = words;
            for part in [
                &format!("n holds an immutable reference to the value in size’s {variant} variant."),
                "println! borrows n immutably",
                "Both borrows end when println! returns.",
                &note,
            ] {
                rest = rest.split_once(part).unwrap_or_else(|| panic!("{part:?} on L{line}: {words}")).1;
            }
            assert!(!words.contains(other), "{words}");
        }
        let node = doc.descendants().filter(|n| n.is_element()).position(|n| n == dot).unwrap();
        let on_dot: Vec<_> = rows.iter().enumerate().filter(|(_, r)| r["node"] == node).collect();
        let [(start, store), (_, read), (_, end), .., (index, note)] = on_dot.as_slice()
            else { panic!("incomplete group on L{line}") };
        assert_eq!(store["phrase"], "PatternReference");
        assert_eq!(read["phrase"]["PatternUse"]["mac"], "println");
        assert_eq!(end["phrase"], "PatternEnds");
        let place = &store["fact"]["dest"];
        assert_eq!(place, &read["fact"]["holder"]);
        assert_eq!(place, &end["fact"]["loan"]["source"]);
        assert_eq!(place, &note["fact"]["label"]["Declaration"]["place"]);
        assert_eq!(store["interval"]["limit"]["Payload"]["variant"], variant);
        assert_eq!(note["witness"], store["witness"]);
        assert_eq!(note["fact"]["label"]["Declaration"]["site"]["line"], line.parse::<u64>().unwrap());
        groups.push(*start);
        notes.push(*index);
    }
    let (a, b) = (notes[0], notes[1]);
    let declaration = |i: usize| rows[i]["fact"]["label"]["Declaration"].clone();
    assert_ne!(declaration(a)["place"]["id"], declaration(b)["place"]["id"]);
    // Change even the trusted side. A matching spelling, a real
    // declaration on another arm or an unrelated caption is insufficient.
    for (path, bad) in [
        ("/fact/label/Declaration", declaration(b)),
        ("/fact/label/Declaration/place", declaration(b)["place"].clone()),
        ("/fact/label/Declaration/site", declaration(b)["site"].clone()),
        ("/fact/label/Declaration/hash", json!(99999)),
        ("/fact/label/Declaration/alias", json!("n")),
        ("/witness", rows[b]["witness"].clone()),
        ("/arm", rows[groups[1]]["arm"].clone()),
        ("/route", json!(["bb999[0]"])),
        ("/phrase", json!("PatternEnds")),
    ] {
        let mut changed = rows.clone();
        *changed[a].pointer_mut(path).unwrap() = bad;
        assert_ne!(rows[a], changed[a], "{path}");
        assert_eq!(replay::audit(&doc, svg, &changed, &changed), Err("different pattern declaration"), "{path}");
    }
    // A real declaration cannot disguise a second, unrelated action.
    let mut changed = rows.clone();
    changed[a]["fact"]["label"] = json!({"Temporary":{"ty":"u32"}});
    assert_eq!(replay::audit(&doc, svg, &changed, &changed),
        Err("different pattern reference or macro return"));
    // Losing a heading's certificate invalidates the dependent note.
    let mut changed = rows.clone();
    let hdr = changed.iter_mut().find(|r| {
        r["fact"]["label"]["Column"]["place"] == declaration(a)["place"]
            && r["fact"]["label"]["Column"]["bracket"] == false
    }).unwrap();
    hdr["fact"]["label"]["Column"]["declaration"] = Value::Null;
    assert_eq!(replay::audit(&doc, svg, &changed, &changed), Err("different pattern declaration"));
}

#[test]
fn one_bare_arm_still_has_the_borrow_and_declaration() {
    let dir = tempfile::tempdir().unwrap();
    let single = SIZE.replace("println!(\"{n} ft\")", "drop(*n)");
    let (output, log) = render_panels(dir.path(), "one_declared_arm", &single, false);
    assert!(output.get("warnings").is_none());
    let rows = log["records"].as_array().unwrap();
    let mut groups = rows.iter().filter(|r| r["phrase"] == "PatternReference");
    let first = groups.next().unwrap();
    assert!(groups.next().is_none());
    assert_eq!(first["interval"]["limit"]["Payload"]["variant"], "Metres");
    assert!(rows.iter().any(|r| r["node"] == first["node"]
        && r["explain"] == "n was declared on L9." && r["brief"] == "n from L9."));
}
