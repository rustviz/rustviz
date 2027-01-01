//! Index gives a reference. The consumer decides how long it is needed.
use super::*;

fn index(body: &Value, call: usize, receiver: usize) {
    assert_eq!(body["decision"], "Inside");
    let h = &body["values"]["Ok"];
    let event = &h["events"][call];
    assert_eq!(event["definition"], "std::ops::Index::index");
    assert_eq!(event["requires"].as_array().unwrap().len(), 1);
    assert_eq!(event["requires"][0]["position"], 0);
    assert_eq!(event["args"][0], json!({"From":receiver}));
    assert_eq!(h["events"][call - 1]["call"], call);
    assert!(body["proof"]["Ok"]["loans"]["instances"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["call"] == call && a["result"].is_number()));
}

#[test]
fn using_the_reference_keeps_the_vector_borrowed() {
    let bodies = checked("55/first_item");
    index(&bodies[0], 3, 1);
    let h = &bodies[0]["values"]["Ok"];
    assert_eq!(h["events"][1]["mode"], "Share");
    assert_eq!(h["events"][4]["input"], json!({"From":3}));
    index(&bodies[1], 8, 6);
    let h = &bodies[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"8":[6]}));
    assert_eq!(h["shared"]["ends"][1]["after"], 12);
    let src = include_str!("55/first_item.rs");
    let push = "words.push(String::new());";
    check_edit(src, h, 11, 0, "exclusive", push, &[("E0502", 11, 10)]);
    check_edit(src, h, 12, 0, "exclusive", push, &[]);
    check_edit(
        src,
        h,
        13,
        1,
        "read",
        "let other = name;",
        &[("E0502", 12, 10)],
    );
}

#[test]
fn both_bounds_are_copied_in_order() {
    let bodies = checked("55/text_range");
    index(&bodies[0], 7, 3);
    index(&bodies[1], 8, 4);
    let h = &bodies[1]["values"]["Ok"];
    let e = &h["events"];
    assert_eq!(e[8]["args"], json!([{"From":4},{"From":5},{"From":6}]));
    assert_eq!(e[8]["result"], json!({"Shared":"Str"}));
    for (slot, k) in [(1, 5), (2, 6)] {
        assert_eq!(e[k]["mode"], "Copy");
        assert_eq!(e[k]["source"]["slot"], slot);
    }
    let src = include_str!("55/text_range.rs");
    // Shadowing puts the value back under the same spelling.
    // A plain move would also prevent the final move into whole.
    check_insertion(src, 12, "let s = s;", false, &[("E0505", 12, 11)]);
    check_insertion(src, 13, "let s = s;", true, &[]);
    check_edit(
        src,
        h,
        13,
        0,
        "take",
        "let other = s;",
        &[("E0382", 14, 13)],
    );
    check_edit(
        src,
        h,
        14,
        3,
        "read",
        "let again = word;",
        &[("E0505", 13, 11)],
    );
}

#[test]
fn the_full_range_requires_no_bounds_and_the_outer_call_keeps_the_loan() {
    let bodies = checked("55/all_the_text");
    index(&bodies[1], 4, 2);
    let h = &bodies[1]["values"]["Ok"];
    assert_eq!(h["events"][4]["args"], json!([{"From":2}]));
    assert_eq!(h["shared"]["results"], json!({"4":[2],"6":[2]}));
    let src = include_str!("55/all_the_text.rs");
    check_insertion(src, 10, "let line = line;", false, &[("E0505", 10, 9)]);
    check_insertion(src, 11, "let line = line;", true, &[]);
    check_edit(
        src,
        h,
        12,
        1,
        "read",
        "let copy = word;",
        &[("E0505", 11, 9)],
    );
}

#[test]
fn a_copy_uses_the_pointer_after_the_call_and_leaves_the_vector_free() {
    let bodies = checked("55/copied_number");
    index(&bodies[0], 9, 6);
    let h = &bodies[0]["values"]["Ok"];
    let e = &h["events"];
    assert_eq!(e[9]["result"], json!({"Shared":"I32"}));
    assert_eq!(e[10]["input"], json!({"From":9}));
    assert_eq!(
        h["shared"]["ends"][1],
        json!({"issue":6,"after":10,"by":{"Element":{"call":9}}})
    );
    let facts = &bodies[0]["proof"]["Ok"]["loans"];
    assert_ne!(facts["ends"][1]["after"], facts["instances"][1]["at"]);
    let src = include_str!("55/copied_number.rs");
    check_edit(src, h, 8, 0, "exclusive", "values.push(7);", &[]);
    check_edit(src, h, 9, 2, "read", "let copy = number;", &[]);
}

#[test]
fn grouped_subscripts_end_at_the_bracket_and_keep_the_inner_names() {
    for (name, src, old, new) in [
        (
            "first_item",
            include_str!("55/first_item.rs"),
            "&words[0]",
            "&(words[\n    0\n    ]\n    )",
        ),
        (
            "text_range",
            include_str!("55/text_range.rs"),
            "&s[start..end]",
            "&(s[\n    start..\n    end\n    ]\n    )",
        ),
        (
            "copied_number",
            include_str!("55/copied_number.rs"),
            "values[i]",
            "(values[\n    i\n    ]\n    )",
        ),
    ] {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let file = dir.path().join(format!("{name}.rs"));
        let code = src.replace(old, new);
        std::fs::write(&file, &code).unwrap();
        let rows = trace_path("checked", name, &file);
        let brackets: Vec<_> = code
            .lines()
            .enumerate()
            .filter_map(|(i, line)| (line.trim() == "]").then_some(i + 1))
            .collect();
        assert_eq!(rows.len(), brackets.len());
        for (r, end) in rows.iter().zip(&brackets) {
            assert_eq!(r["decision"], "Inside", "{name}: {r}");
            assert!(
                r["proof"]["Ok"].is_object(),
                "{name} {:?}",
                r["proof"]["Err"]
            );
            let e = r["values"]["Ok"]["events"].as_array().unwrap();
            let k = e
                .iter()
                .position(|a| a["definition"] == "std::ops::Index::index")
                .unwrap();
            assert_eq!(e[k]["row"], *end);
            assert_eq!(e[k - 1]["row"], *end);
        }
        let page = output("page", name, &file);
        let xml = roxmltree::Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
        let mut links = vec![];
        for node in xml.descendants().filter(|x| x.is_element()) {
            match node.text() {
                Some("[" | "]") if node.attribute("class") == Some("fn") => {
                    links.push(node.attribute("hash").unwrap())
                }
                Some("start" | "end" | "i") if node.attribute("class").is_some() => {
                    assert_eq!(node.attribute("class"), Some("var"))
                }
                _ => {}
            }
        }
        assert_eq!(links.len(), brackets.len() * 2);
        assert!(links.chunks_exact(2).all(|p| p[0] == p[1]));
    }
}

#[test]
fn a_write_a_builtin_subscript_and_a_spelled_record_are_different() {
    let rows = membership(
        "other_indices",
        r#"
fn change(mut v:Vec<i32>){ v[0]=42; }
fn array(a:[i32;4]){ let n=a[0]; }
fn slice(a:&[i32]){ let n=&a[0]; }
fn spelled(s:String){let piece=&s[std::ops::Range {start:0,end:1}];}
fn main(){}
"#,
    );
    for r in &rows[..4] {
        assert_eq!(r["decision"], "Outside", "{r}");
    }
}
