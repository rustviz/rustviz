//! A method returning a slice, the call which receives it, and the
//! separate evidence needed to name the storage behind the slice.
use super::*;

#[test]
fn a_slice_copy_transmits_the_obligation_and_shares_the_loss() {
    let rows = checked("32/slice");
    assert_eq!(ledger(&rows), [("share", "Inside"), ("last", "Inside")]);
    let src = include_str!("32/slice.rs");
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(h["events"][3]["slice_of"], 0);
    assert_eq!(h["shared"]["results"], json!({"3":[1]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 8);
    assert_eq!(ops(h)[8], ("Inspect", 5));
    for receipt in ["4", "7"] {
        let r = &h["shared"]["references"][receipt];
        assert_eq!(r["origin"], json!({"Result":3}));
        assert_eq!(r["lost"], json!({"Replace":10}));
    }
    check_edit(
        src,
        h,
        5,
        0,
        "exclusive",
        "let probe = &mut s;",
        &[("E0502", 5, 4)],
    );
    check_edit(src, h, 6, 0, "exclusive", "let probe = &mut s;", &[]);
    check_edit(src, h, 7, 1, "read", "r;", &[("E0506", 6, 4)]);
    check_edit(src, h, 7, 2, "read", "q;", &[("E0506", 6, 4)]);
}

#[test]
fn discarded_stored_and_inspected_slices_have_different_ends() {
    let rows = checked("32/slice");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"3":[1],"7":[5],"11":[9]}));
    for (i, (at, kind, line)) in [(2, "Complete", 10), (8, "Write", 12), (13, "Inspect", 13)]
        .into_iter()
        .enumerate()
    {
        assert_eq!(h["shared"]["ends"][i]["after"], at);
        assert_eq!(ops(h)[at], (kind, line));
    }
    let src = include_str!("32/slice.rs");
    for row in [11, 13, 14] {
        check_edit(src, h, row, 0, "exclusive", "let probe = &mut s;", &[]);
    }
    check_edit(src, h, 15, 1, "read", "q;", &[("E0505", 14, 12)]);
    check_edit(src, h, 15, 2, "read", "z;", &[("E0505", 14, 13)]);
}

#[test]
fn the_book_caller_uses_both_positions_but_only_one_local_loan() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/book/c10_06_longest.rs");
    let rows = trace_path("checked", "c10_06_longest", &file);
    assert_eq!(ledger(&rows), [("longest", "Outside"), ("main", "Inside")]);
    let h = &rows[1]["values"]["Ok"];
    assert!(rows[1]["proof"]["Ok"].is_object());
    assert_eq!(h["events"][6]["slice_of"], 0);
    assert_eq!(h["events"][9]["args"], json!([{"From":6},{"From":7}]));
    assert_eq!(h["events"][9]["requires"].as_array().unwrap().len(), 2);
    assert_eq!(h["shared"]["results"], json!({"6":[4],"9":[4]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 13);
    assert_eq!(ops(h)[13], ("Complete", 9));
    let src = std::fs::read_to_string(file).unwrap();
    check_edit(
        &src,
        h,
        9,
        0,
        "take",
        "let old = string1;",
        &[("E0505", 9, 8)],
    );
    check_edit(&src, h, 10, 0, "take", "let old = string1;", &[]);

    let rows = checked("32/two_inputs");
    let src = include_str!("32/two_inputs.rs");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"5":[3],"8":[3]}));
    check_edit(
        src,
        h,
        10,
        0,
        "exclusive",
        "let probe = &mut string1;",
        &[("E0502", 10, 9)],
    );
    check_edit(src, h, 10, 1, "exclusive", "let probe = &mut string2;", &[]);
    check_edit(src, h, 11, 0, "exclusive", "let probe = &mut string1;", &[]);
    check_edit(src, h, 12, 2, "read", "result;", &[("E0505", 11, 9)]);
}

#[test]
fn a_waiting_slice_and_a_returned_slice_reach_different_calls() {
    let rows = checked("32/slice_argument");
    let h = &rows[2]["values"]["Ok"];
    let src = include_str!("32/slice_argument.rs");
    assert_eq!(h["shared"]["results"], json!({"3":[1],"9":[7],"11":[7]}));
    for (i, at, row) in [(0, 5, 9), (1, 15, 11)] {
        assert_eq!(h["shared"]["ends"][i]["after"], at);
        assert_eq!(ops(h)[at], ("Complete", row));
    }
    check_edit(
        src,
        h,
        8,
        0,
        "exclusive",
        "let probe = &mut s;",
        &[("E0502", 8, 7)],
    );
    check_edit(src, h, 10, 0, "exclusive", "let probe = &mut s;", &[]);
    check_edit(
        src,
        h,
        11,
        0,
        "assign",
        r#"s = String::from("new");"#,
        &[("E0506", 11, 10)],
    );
    check_edit(src, h, 12, 0, "exclusive", "let probe = &mut s;", &[]);
}

#[test]
fn the_resolved_method_can_have_a_raw_spelling_but_needs_a_named_owner() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("spelling.rs");
    std::fs::write(
        &file,
        r#"type Text = String;
fn spell(s: Text) {
    let r = (s).r#as_str();
    let q = r;
}
fn indirect(s: &String) { let x = s.as_str(); }
fn temp(s: String) { s.clone().as_str(); }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "spelling", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("spell", "Inside"),
            ("indirect", "Outside"),
            ("temp", "Outside")
        ]
    );
    assert_eq!(rows[0]["values"]["Ok"]["events"][3]["slice_of"], 0);
    let p = output("page", "spelling", &file);
    let panel = p["timeline_panel"].as_str().unwrap();
    assert!(panel.contains("r is assigned an immutable reference into s."));
    assert!(panel.contains("s is borrowed immutably by r#as_str."));
}

#[test]
fn the_same_spelling_and_lifetime_promise_do_not_prove_the_same_origin() {
    let rows = checked("32/namesake");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"3":[1],"8":[6]}));
    let events = &h["events"];
    assert_eq!(events[3]["slice_of"], 0);
    assert!(events[8].get("slice_of").is_none());
    let src = include_str!("32/namesake.rs");
    check_edit(src, h, 10, 1, "read", "a;", &[("E0505", 9, 6)]);
    check_edit(src, h, 10, 2, "read", "b;", &[("E0505", 9, 7)]);
}
