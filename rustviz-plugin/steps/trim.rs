//! Each call keeps its own input set even when its result is
//! the next receiver and there is no intermediate written name.
use super::*;

#[test]
fn printing_the_result_is_the_last_use_of_the_slice() {
    let rows = checked("52/trimmed");
    assert_eq!(ledger(&rows), [("main", "Inside")]);
    let h = &rows[0]["values"]["Ok"];
    let src = include_str!("52/trimmed.rs");
    let shared = &h["shared"];
    assert_eq!(shared["slices"], json!([2]));
    assert_eq!(shared["results"], json!({"4":[2]}));
    assert_eq!(shared["arguments"]["7"]["issues"], json!([7, 2]));
    assert_eq!(shared["ends"][0]["after"], 8);
    assert_eq!(ops(h)[8], ("Complete", 6));
    assert_eq!(h["events"][4]["requires"][0]["position"], 0);
    assert!(h["events"][4].get("slice_of").is_none());
    assert_eq!(shared["references"]["5"]["lost"], json!({"Move":10}));
    check_edit(src, h, 7, 1, "read", "let again = word;", &[]);
    check_edit(
        src,
        h,
        8,
        1,
        "read",
        "let again = word;",
        &[("E0505", 7, 5)],
    );
}

#[test]
fn the_result_waits_for_len_even_without_a_local_name() {
    let rows = checked("52/length");
    assert_eq!(ledger(&rows), [("width", "Inside"), ("main", "Inside")]);
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"4":[2]}));
    assert_eq!(
        h["shared"]["ends"][0],
        json!({
            "issue":2, "after":5, "by":{"Argument":{"operand":4, "call":6}}
        })
    );
    assert_eq!(ops(h)[5], ("Complete", 9));
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/book/m_12_method_chain_trim_len.rs");
    let book = trace_path("checked", "m_12_method_chain_trim_len", &file);
    assert_eq!(ledger(&book), [("main", "Inside")]);
    assert!(book[0]["proof"]["Ok"].is_object());
    let value = &book[0]["values"]["Ok"];
    assert_eq!(value["shared"]["ends"][0], h["shared"]["ends"][0]);
    check_edit(
        &std::fs::read_to_string(file).unwrap(),
        value,
        4,
        0,
        "take",
        "let old = s;",
        &[],
    );
}

#[test]
fn a_copy_or_a_reborrow_keeps_the_earlier_owner() {
    let rows = checked("52/trim_receivers");
    assert_eq!(
        ledger(&rows),
        [
            ("text", "Inside"),
            ("saved", "Inside"),
            ("check", "Inside"),
            ("lengths", "Inside")
        ]
    );
    for row in &rows[..2] {
        let h = &row["values"]["Ok"];
        assert_eq!(h["shared"]["results"], json!({"3":[]}));
        assert_eq!(h["events"][3]["requires"][0]["position"], 0);
        assert_eq!(h["events"][1]["mode"], "Copy");
    }
    assert!(rows[0]["values"]["Ok"]["shared"].get("slices").is_none());
    assert_eq!(rows[1]["values"]["Ok"]["shared"]["slices"], json!([1]));
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"3":[1],"5":[1],"10":[1]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 11);
    assert_eq!(ops(h)[11], ("Complete", 13));
    let src = include_str!("52/trim_receivers.rs");
    check_edit(
        src,
        h,
        13,
        0,
        "exclusive",
        "let another = &mut title;",
        &[("E0502", 13, 12)],
    );
    check_edit(src, h, 14, 0, "exclusive", "let another = &mut title;", &[]);
    check_edit(
        src,
        h,
        15,
        1,
        "read",
        "let again = view;",
        &[("E0502", 14, 12)],
    );
    let literals = &rows[3]["values"]["Ok"];
    assert_eq!(literals["shared"]["results"], json!({"1":[],"6":[]}));
    for k in [1, 6] {
        assert_eq!(literals["events"][k]["args"], json!(["Constant"]));
        assert_eq!(literals["events"][k]["requires"][0]["position"], 0);
    }
}

#[test]
fn a_local_trim_can_return_a_literal_without_keeping_the_receiver_borrowed() {
    let rows = checked("52/other_trim");
    assert_eq!(
        ledger(&rows),
        [("Book::trim", "Inside"), ("read", "Inside")]
    );
    let h = &rows[1]["values"]["Ok"];
    assert!(h["events"][3].get("requires").is_none());
    assert_eq!(h["shared"]["results"], json!({"3":[]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 2);
    assert_eq!(ops(h)[2], ("Complete", 12));
    check_edit(
        include_str!("52/other_trim.rs"),
        h,
        14,
        1,
        "read",
        "let again = title;",
        &[],
    );
}
