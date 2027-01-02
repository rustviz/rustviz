//! A method returning a slice, the call which receives it, and the
//! separate evidence needed to name the storage behind the slice.
use super::*;

#[test]
fn a_saved_string_reference_lends_its_referent_but_its_own_slot_is_free() {
    let rows = checked("38/saved_string");
    assert_eq!(
        ledger(&rows),
        [
            ("view", "Inside"),
            ("saved", "Inside"),
            ("read_again", "Inside")
        ]
    );
    let via = &rows[0]["values"]["Ok"];
    assert_eq!(via["shared"]["results"], json!({"3":[]}));
    assert_eq!(via["events"][3]["slice_of"], 0);
    assert_eq!(ops(via)[4], ("Return", 3));

    let src = include_str!("38/saved_string.rs");
    let h = &rows[1]["values"]["Ok"];
    for (arg, call) in [(4usize, 6usize), (9, 11)] {
        assert_eq!(h["events"][arg]["mode"], "Copy");
        assert_eq!(h["events"][arg]["receipt"], 2);
        let e = &h["events"][call];
        assert_eq!(e["args"], json!([{"From":arg}]));
        assert_eq!(e["slice_of"], 1);
        assert_eq!(e["requires"][0]["position"], 0);
    }
    assert_eq!(h["shared"]["results"], json!({"6":[1],"11":[1]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 16);
    assert_eq!(ops(h)[16], ("Complete", 9));
    for v in ["2", "7", "12"] {
        assert_eq!(
            h["shared"]["references"][v]["lost"],
            json!({"Activation":20})
        );
    }
    check_edit(
        src,
        h,
        9,
        0,
        "exclusive",
        "let probe=&mut text;",
        &[("E0502", 9, 6)],
    );
    check_edit(src, h, 10, 0, "exclusive", "let probe=&mut text;", &[]);
    for (slot, read) in [(1, "p;"), (2, "v;"), (3, "same;")] {
        check_edit(src, h, 11, slot, "read", read, &[("E0502", 10, 6)]);
    }
    let again = &rows[2]["values"]["Ok"];
    assert_eq!(again["shared"]["results"], json!({"3":[]}));
    check_edit(src, again, 15, 0, "exclusive", "let probe=&mut p;", &[]);
    check_edit(src, again, 16, 0, "exclusive", "let probe=&mut p;", &[]);
}

#[test]
fn an_explicit_address_and_a_receiver_borrow_issue_one_loan_each() {
    let rows = checked("38/written_slice");
    assert_eq!(
        ledger(&rows),
        [
            ("two", "Inside"),
            ("different_path", "Inside"),
            ("borrowed_once", "Inside")
        ]
    );
    let h = &rows[0]["values"]["Ok"];
    for (k, e) in [(1usize, 3usize), (4, 6), (9, 11)] {
        assert_eq!(h["events"][k]["op"], "Borrow");
        assert_eq!(h["events"][e]["slice_of"], 0);
        assert_eq!(h["events"][e]["args"], json!([{"From":k}]));
    }
    assert_eq!(h["shared"]["results"], json!({"3":[1],"6":[4],"11":[9]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 2);
    for j in [1usize, 2] {
        assert_eq!(h["shared"]["ends"][j]["after"], 16);
    }
    let src = include_str!("38/written_slice.rs");
    check_edit(src, h, 7, 0, "exclusive", "let probe=&mut s;", &[]);
    check_edit(
        src,
        h,
        9,
        0,
        "assign",
        "s = String::new();",
        &[("E0506", 9, 7)],
    );
    check_edit(src, h, 11, 1, "read", "a;", &[("E0506", 10, 7)]);
    check_edit(src, h, 11, 2, "read", "b;", &[("E0506", 10, 8)]);
    let alias = &rows[1]["values"]["Ok"];
    assert_eq!(
        alias["events"][3]["definition"],
        "std::string::String::as_str"
    );
    assert_eq!(alias["shared"]["results"], json!({"3":[]}));
    let written = &rows[2]["values"]["Ok"];
    assert_eq!(written["shared"]["results"], json!({"3":[1]}));
    assert_eq!(written["shared"]["ends"][0]["after"], 8);
}

#[test]
fn a_slice_through_a_call_result_inherits_all_of_its_requirements() {
    let rows = checked("38/slice_origins");
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(
        h["shared"]["results"],
        json!({"5":[2,3],"10":[2,3],"15":[2,3]})
    );
    assert_eq!(h["events"][10]["slice_of"], 2);
    assert!(h["events"][15].get("slice_of").is_none());
    let src = include_str!("38/slice_origins.rs");
    for (slot, op) in [(0, "let probe=&mut x;"), (1, "let probe=&mut y;")] {
        check_edit(src, h, 10, slot, "exclusive", op, &[("E0502", 10, 7)]);
        check_edit(src, h, 11, slot, "exclusive", op, &[]);
    }
    for (slot, op) in [(2, "p;"), (3, "a;"), (4, "b;")] {
        check_edit(src, h, 12, slot, "read", op, &[("E0502", 11, 7)]);
    }
}

#[test]
fn using_the_view_finishes_before_the_push_needs_exclusive_access() {
    let rows = checked("38/slice_forward");
    let read = &rows[1]["values"]["Ok"];
    assert_eq!(read["shared"]["results"], json!({"3":[],"8":[]}));
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"7":[1]}));
    assert_eq!(
        h["shared"]["ends"][0],
        json!({"issue":1,"after":8,"by":{"Argument":{"operand":7,"call":9}}})
    );
    assert_eq!(
        h["shared"]["references"]["2"]["lost"],
        json!({"Activation":11})
    );
    assert_eq!(ops(h)[8], ("Complete", 13));
    assert_eq!(ops(h)[11], ("Call", 15));
    let src = include_str!("38/slice_forward.rs");
    check_edit(src, h, 14, 1, "read", "p;", &[]);
    check_edit(src, h, 16, 1, "read", "p;", &[("E0502", 12, 11)]);
}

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
    assert_eq!(ledger(&rows), [("longest", "Inside"), ("main", "Inside")]);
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
fn the_resolved_method_can_borrow_a_name_or_a_fresh_value() {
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
fn through_unique(p: &mut String) { let r = p.as_str(); }
fn explicit_unique(p: &mut String) { let r = String::as_str(p); }
fn temporary(s: String) { String::as_str(&s.clone()); }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "spelling", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("spell", "Inside"),
            ("indirect", "Inside"),
            ("temp", "Inside"),
            ("through_unique", "Inside"),
            ("explicit_unique", "Inside"),
            ("temporary", "Inside")
        ]
    );
    for n in [2, 5] {
        let h = &rows[n]["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        let address = events.iter().position(|e| e["op"] == "Lend").unwrap();
        let call = events
            .iter()
            .position(|e| {
                e["definition"]
                    .as_str()
                    .is_some_and(|x| x.ends_with("::as_str"))
            })
            .unwrap();
        assert_eq!(h["shared"]["results"][call.to_string()], json!([address]));
        assert!(events[call]["slice_of"].is_null());
        assert_eq!(events[call + 1]["op"], "EndTemporary");
        assert_eq!(events[call + 1]["value"], events[address]["value"]);
    }
    assert_eq!(rows[0]["values"]["Ok"]["events"][3]["slice_of"], 0);
    for row in &rows[3..=4] {
        let h = &row["values"]["Ok"];
        assert_eq!(
            h["events"][1]["access"],
            json!({"kind":"Shared","through":true})
        );
        assert_eq!(h["events"][3]["slice_of"], 0);
        assert_eq!(h["shared"]["results"], json!({"3":[1]}));
    }
    let p = output("page", "spelling", &file);
    let panel = p["timeline_panel"].as_str().unwrap();
    assert!(panel.contains("r is assigned an immutable reference into s."));
    assert!(panel.contains("s is borrowed immutably by r#as_str."));
    assert!(panel.contains("r is assigned a slice of the String that p refers to."));
    assert!(panel.contains("using r keeps what p points to borrowed."));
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
