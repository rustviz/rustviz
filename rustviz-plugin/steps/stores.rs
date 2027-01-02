//! Read the two histories even for a field with no separate axis.
//! At a break test one edit against the entire unchanged suffix.
use super::*;

fn history<'a>(cases: &'a [Value], name: &str) -> &'a Value {
    let row = cases.iter().find(|r| r["name"] == name).unwrap();
    assert_eq!(row["decision"], "Inside", "{name}");
    &row["values"]["Ok"]
}

#[test]
fn the_last_hole_and_the_last_old_value_are_different_questions() {
    let cases = checked("71/mail");
    let h = history(&cases, "replace");
    let e = &h["events"];
    assert_eq!(e[4]["cause"], json!({"Field":{"slot":0,"index":1}}));
    assert_eq!(e[4]["value"], 0);
    assert_eq!(e[5]["op"], "WriteField");
    assert_eq!(e[5]["input"], json!({"From":3}));
    assert_eq!(e[6]["receipt"], 5);
    assert_eq!(e[9]["input"], json!({"From":8}));
    assert_eq!(e[10]["receipt"], 0); // the whole
    assert_eq!(h["parts"]["drops"]["4"], json!([{"index":1,"receipt":0}]));
    for (row, state, child) in [
        (10, json!({"Full":0}), json!({"Full":5})),
        (11, json!({"Partial":0}), json!({"Moved":6})),
        (12, json!({"Full":0}), json!({"Full":9})),
    ] {
        let user = &gap(h, row)[0];
        assert_eq!(user["state"], state);
        assert_eq!(user["fields"][0]["state"], json!({"Full":0}));
        assert_eq!(user["fields"][1]["state"], child);
    }
    let empty = history(&cases, "empty");
    for at in [22, 23] {
        assert_eq!(gap(empty, at)[0]["state"], json!({"Partial":0}));
    }
    assert_eq!(gap(empty, 24)[0]["state"], json!({"Full":0}));
    for (name, drop) in [("one_left", "10"), ("one_old", "9")] {
        // A close and a whole replacement can each owe exactly
        // the second field, from the later installation.
        let h = history(&cases, name);
        assert_eq!(h["parts"]["drops"][drop], json!([{"index":1,"receipt":7}]));
    }
}

#[test]
fn the_rhs_supplies_both_the_old_and_the_new_value() {
    let cases = checked("71/mail");
    let h = history(&cases, "twice");
    let e = &h["events"];
    assert_eq!(e[4]["cause"], json!({"Replace":0}));
    assert_eq!(e[7]["cause"], json!({"Field":{"slot":0,"index":0}}));
    assert_eq!(e[8]["input"], json!({"From":6}));
    assert_eq!(
        h["parts"]["drops"],
        json!({
            "4":[{"index":0,"receipt":0}],
            "7":[{"index":0,"receipt":5}],
            "9":[{"index":0,"receipt":8},{"index":1,"receipt":5}]
        })
    );
    let h = history(&cases, "self_move");
    assert!(h["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["row"] != 59 || e["op"] != "Drop"));
}

#[test]
fn a_write_repairs_one_move_and_blocks_another() {
    let cases = checked("71/mail");
    let src = include_str!("71/mail.rs");
    let h = history(&cases, "below");
    check_edit(src, h, 16, 0, "fields.1.take", "let v=user.email;", &[]);
    check_edit(src, h, 16, 0, "take", "let v=user;", &[("E0382", 17, 16)]);
    let h = history(&cases, "replace");
    check_edit(src, h, 9, 0, "fields.1.take", "let v=user.email;", &[]);
    check_edit(
        src,
        h,
        9,
        0,
        "fields.0.take",
        "let v=user.name;",
        &[("E0382", 13, 9)],
    );
    check_edit(
        src,
        h,
        10,
        0,
        "fields.1.take",
        "let v=user.email;",
        &[("E0382", 11, 10)],
    );
    check_edit(
        src,
        h,
        11,
        0,
        "fields.1.assign",
        "user.email=String::new();",
        &[],
    );
}

#[test]
fn the_compound_read_uses_the_destination_after_the_rhs() {
    let cases = checked("71/birthday");
    let changed = &history(&cases, "swap_in")["events"];
    assert_eq!(changed[4]["op"], "Write");
    assert_eq!(changed[5]["op"], "Call");
    assert_eq!(changed[6]["mode"], "Update");
    assert_eq!(changed[6]["receipt"], 4);
    assert_eq!(changed[7]["args"], json!([{"From":6},{"From":5}]));
    assert_eq!(changed[8]["input"], json!({"Computed":7}));
    assert_eq!(changed[9]["receipt"], 8);

    let h = history(&cases, "birthday");
    let src = include_str!("71/birthday.rs");
    check_edit(src, h, 10, 0, "fields.1.assign", "user.age=1;", &[]);
    check_edit(
        src,
        h,
        10,
        0,
        "fields.0.assign",
        "user.name=String::new();",
        &[("E0506", 10, 9)],
    );
    assert_eq!(gap(h, 11)[0]["fields"][1]["state"], json!({"Full":6}));
}

#[test]
fn a_receipt_and_the_latest_possible_change_to_it() {
    let cases = checked("71/versions");
    let h = history(&cases, "send");
    assert_eq!(
        h["shared"]["loans"]["5"],
        json!({"owner":0,"field":0,"receipt":4})
    );
    assert_eq!(
        h["shared"]["at_reservation"]["8"],
        json!([{"issue":5,"by":{"Named":{"slot":2,"receipt":6}}}])
    );
    assert_eq!(gap(h, 20)[2]["invalid"], json!({"Activation":13}));
    assert_eq!(h["events"][14]["receipt"], 4);
    assert_eq!(
        h["shared"]["contents"]["14"],
        json!({"root":0,"path":[0],"since":13})
    );

    let h = history(&cases, "erase");
    assert_eq!(h["events"][15]["receipt"], 5);
    assert_eq!(
        h["shared"]["contents"]["15"],
        json!({"root":0,"path":[1],"since":14})
    );
    let h = history(&cases, "old_grant");
    assert!(gap(h, 65)[3]["invalid"].is_null());
    assert_eq!(gap(h, 66)[3]["invalid"], json!({"Replace":13}));
    assert_eq!(h["events"][13]["value"], 5);

    let h = history(&cases, "pending");
    assert_eq!(h["events"][7]["args"], json!([{"From":2},{"From":6}]));
    let stale = cases.iter().find(|r| r["name"] == "stale").unwrap();
    assert_eq!(stale["written"]["Err"]["reason"], "ChangedOperand");
}

#[test]
fn a_pointer_can_write_the_field_but_a_block_rhs_is_still_excluded() {
    let cases = checked("71/limits");
    for row in &cases[..2] {
        assert_eq!(row["written"]["Err"]["reason"], "BlockAssignment");
    }
    let h = history(&cases, "pointer");
    assert_eq!(h["events"][1]["op"], "Store");
    assert_eq!(h["events"][1]["field"]["spelling"], "age");
    assert_eq!(h["events"][1]["receipt"], 0);
    history(&cases, "adjacent");
}
