//! The result's supplier and the signature's requirements are two
//! different questions, even when the body always returns x.
use super::*;

#[test]
fn two_equal_inputs_do_not_make_two_returns() {
    let rows = checked("30/positions");
    assert_eq!(
        ledger(&rows),
        [
            ("both", "Inside"),
            ("first", "Inside"),
            ("ties", "Inside"),
            ("independent", "Inside"),
            ("twice", "Inside")
        ]
    );
    let body = &rows[0]["values"]["Ok"];
    assert_eq!(
        ops(body),
        [("Enter", 3), ("Enter", 3), ("Read", 3), ("Return", 3)]
    );
    assert_eq!(body["events"][2]["source"]["slot"], 0);
    assert_eq!(body["events"][3]["input"], json!({"From":2}));
    let loans = &rows[0]["proof"]["Ok"]["loans"];
    assert_eq!(loans["promise"][1], one_definition(&loans["flows"]["1"])[0]);
    assert_eq!(loans["promise"][1], one_definition(&loans["flows"]["2"])[0]);
    assert!(
        rows[2]["lowered"]["Ok"]["size"]["witnesses"]
            .as_u64()
            .unwrap()
            > 0
    );
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"5":[2,3]}));
    for key in ["6", "9"] {
        assert_eq!(
            h["shared"]["references"][key]["origin"],
            json!({"Result":5})
        );
        assert_eq!(
            h["shared"]["references"][key]["lost"],
            json!({"Replace":11})
        );
    }
    let inputs = &rows[2]["proof"]["Ok"]["loans"]["formals"];
    assert_eq!(inputs[0]["region"], inputs[1]["region"]);
    let separate = &rows[3]["proof"]["Ok"]["loans"]["formals"];
    assert_ne!(separate[0]["region"], separate[1]["region"]);
    assert_eq!(
        rows[3]["values"]["Ok"]["shared"]["results"]["5"],
        json!([2])
    );
}

#[test]
fn a_repeated_argument_is_two_routes_but_a_repeated_borrow_is_two_loans() {
    let rows = checked("30/positions");
    let h = &rows[4]["values"]["Ok"];
    let s = &h["shared"];
    assert_eq!(
        s["results"],
        json!({"4":[1],"10":[7,8],"19":[13],"25":[7,8,13]})
    );
    for k in ["16", "17"] {
        assert_eq!(s["arguments"][k], json!({"call":19,"issues":[13]}));
    }
    let routes = &h["events"][19]["requires"];
    assert_eq!(routes[0]["position"], 0);
    assert_eq!(routes[1]["position"], 1);
    assert_ne!(routes[0]["site"], routes[1]["site"]);
    let last = &gap(h, 26)[0]["demands"];
    assert_eq!(last.as_array().unwrap().len(), 3);
    assert_eq!(last[0]["by"], last[2]["by"]);
    let ends = s["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 5);
    assert!(ends[2..].iter().all(|e| e["after"] == 30));
}

#[test]
fn the_caller_uses_the_signature_on_both_paths() {
    let rows = checked("30/longest");
    assert_eq!(
        ledger(&rows),
        [
            ("longest", "Inside"),
            ("caller", "Inside"),
            ("replace", "Inside")
        ]
    );
    assert_eq!(rows[0]["values"]["Ok"].as_array().unwrap().len(), 2);
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["arguments"]["11"]["issues"], json!([11, 2, 3]));
    for k in [0, 1] {
        assert_eq!(gap(h, 9)[k]["demands"][0]["by"]["Named"]["slot"], 2);
        assert_eq!(gap(h, 10)[k]["demands"][0]["by"]["Named"]["slot"], 3);
        assert_eq!(gap(h, 11)[k]["exclusive"], true);
        assert_eq!(gap(h, 12)[k + 2]["invalid"], json!({"Replace":15}));
    }
    assert_eq!(ops(h)[15], ("Drop", 11));
}

#[test]
fn a_saved_return_and_a_later_read_can_need_different_inputs() {
    let rows = checked("30/forward");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let h = &rows[2]["values"]["Ok"];
    let a = &gap(h, 9)[0]["demands"];
    assert_eq!(a[0]["by"]["Named"]["slot"], 2);
    assert_eq!(a[1]["by"], json!({"Argument":{"operand":8,"call":11}}));
    assert_eq!(gap(h, 9)[1]["demands"][0]["by"], a[1]["by"]);
    assert_eq!(gap(h, 11)[1]["exclusive"], true);
    assert_eq!(gap(h, 11)[0]["exclusive"], false);
    let copied = &rows[4]["values"]["Ok"]["shared"];
    assert_eq!(copied["results"], json!({"3":[],"8":[]}));
    assert_eq!(copied["loans"], json!({}));
}

#[test]
fn the_last_obligation_can_be_a_call_a_store_or_a_later_inspection() {
    let rows = checked("30/last_use");
    let h = &rows[1]["values"]["Ok"];
    let ops = ops(h);
    let ends = h["shared"]["ends"].as_array().unwrap();
    let last: Vec<_> = ends
        .iter()
        .map(|e| ops[e["after"].as_u64().unwrap() as usize])
        .collect();
    assert_eq!(last, [("Complete", 6), ("Write", 8), ("Inspect", 12)]);
    assert_eq!(ops[15..18], [("Write", 11), ("Drop", 12), ("Inspect", 12)]);
    let r = &rows[2]["values"]["Ok"];
    assert_eq!(gap(r, 22)[1]["read"], true);
    assert_eq!(gap(r, 23)[1]["invalid"], json!({"Close":2}));
}

#[test]
fn rustc_checks_each_link_and_each_release_at_the_original_gap() {
    let src = include_str!("30/positions.rs");
    let rows = checked("30/positions");
    let h = &rows[2]["values"]["Ok"];
    check_edit(src, h, 8, 0, "assign", "x = 0;", &[("E0506", 8, 7)]);
    check_edit(src, h, 8, 1, "assign", "y = 0;", &[("E0506", 8, 7)]);
    check_edit(src, h, 9, 1, "assign", "y = 0;", &[]);
    check_edit(src, h, 10, 2, "read", "let probe = r;", &[("E0506", 9, 7)]);
    let h = &rows[3]["values"]["Ok"];
    check_edit(src, h, 15, 1, "assign", "y = 0;", &[]);
    check_edit(src, h, 15, 0, "assign", "x = 0;", &[("E0506", 15, 14)]);
    let rows = checked("30/forward");
    let h = &rows[2]["values"]["Ok"];
    let src = include_str!("30/forward.rs");
    check_edit(
        src,
        h,
        9,
        1,
        "exclusive",
        "let probe = &mut y;",
        &[("E0502", 9, 8)],
    );
    check_edit(src, h, 11, 1, "exclusive", "let probe = &mut y;", &[]);
    let rows = checked("30/last_use");
    let h = &rows[2]["values"]["Ok"];
    let src = include_str!("30/last_use.rs");
    check_edit(src, h, 22, 1, "read", "let probe = r;", &[]);
    check_edit(
        src,
        h,
        23,
        1,
        "read",
        "let probe = r;",
        &[("E0597", 20, 22)],
    );
}

#[test]
fn the_move_of_y_precedes_the_drop_of_x_on_the_same_line() {
    let rows = checked("30/longest");
    let h = &rows[2]["values"]["Ok"];
    let z = &h["shared"]["references"]["6"];
    assert_eq!(&ops(h)[8..11], &[("Read", 17), ("Drop", 17), ("Write", 17)]);
    assert_eq!(z["conflicts"], json!([[2,{"Replace":9}],[3,{"Move":8}]]));
    assert_eq!(z["lost"], json!({"Move":8}));
    assert_eq!(gap(h, 18)[2]["invalid"], z["lost"]);
    let src = include_str!("30/longest.rs");
    check_edit(src, h, 17, 2, "read", "z;", &[]);
    check_edit(
        src,
        h,
        18,
        2,
        "read",
        "z;",
        &[("E0506", 17, 16), ("E0505", 17, 16)],
    );
}
