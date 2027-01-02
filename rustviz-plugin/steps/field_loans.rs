//! A loan of a child can block the complete record. A loan
//! of a sibling must not serve as an obstacle or as a keeper.
use super::*;

fn inside<'a>(cases: &'a [Value], name: &str) -> &'a Value {
    assert!(cases.iter().all(|r| r["decision"] == "Inside"));
    &cases.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
}

#[test]
fn a_field_loan_covers_one_child_and_the_whole() {
    let cases = checked("72/contacts");
    let h = inside(&cases, "send");
    let row = &gap(h, 10)[0];
    for key in ["read", "exclusive", "take", "assign"] {
        assert_eq!(row[key], false);
        assert_eq!(row["fields"][1][key], false);
    }
    // The suffix prints name. It needs the field, but is
    // independent of any temporary loan of name inserted here.
    let text = include_str!("72/contacts.rs");
    check_edit(
        text,
        h,
        10,
        0,
        "fields.0.exclusive",
        "let s=&mut user.name;",
        &[],
    );
    check_edit(
        text,
        h,
        10,
        0,
        "fields.0.take",
        "let s=user.name;",
        &[("E0382", 11, 10)],
    );
    check_edit(text, h, 10, 0, "read", "let s=&user;", &[("E0502", 10, 9)]);
    check_edit(
        text,
        h,
        10,
        0,
        "fields.1.read",
        "let s=&user.email;",
        &[("E0502", 10, 9)],
    );
    check_edit(text, h, 11, 0, "fields.0.take", "let s=user.name;", &[]);
    check_edit(
        text,
        h,
        12,
        0,
        "fields.1.assign",
        "user.email=String::new();",
        &[],
    );
    let h = inside(&cases, "replace");
    let now = &h["shared"]["contents"];
    assert_eq!(now["9"], json!({"root":0,"path":[1],"since":0}));
    assert_eq!(now["10"], now["9"]);
    assert_eq!(now["13"], json!({"root":0,"path":[1],"since":10}));
    assert!(now["11"].is_null()); // original name
    let last = &h["shared"]["references"]["6"];
    assert_eq!(last["ancestor"], 2);
    assert_eq!(last["lost"], json!({"Move":13}));
}

#[test]
fn field_reservations_tell_a_parent_from_a_sibling() {
    let cases = checked("72/field_calls");
    let h = inside(&cases, "waiting");
    let s = &h["shared"];
    assert_eq!(
        s["at_reservation"]["10"],
        json!([{"issue":1,"by":{"Named":{"slot":1,"receipt":2}}},{"issue":7,"by":{"Named":{"slot":3,"receipt":8}}}])
    );
    for receipt in ["2", "8"] {
        assert_eq!(s["references"][receipt]["lost"], json!({"Activation":19}));
    }
    assert!(s["references"]["5"]["lost"].is_null());
    assert_eq!(
        s["writable"]["19"],
        json!([{"root":0,"path":[1],"since":0}])
    );
    let h = inside(&cases, "still");
    assert!(h["shared"]["at_reservation"].is_null());
    let h = inside(&cases, "first");
    assert!(gap(h, 44)[1]["invalid"].is_null());
    assert!(gap(h, 45)[1]["invalid"]["Reservation"].is_number());
    let p = page::draw("72/field_calls");
    let svg = p["timeline_panel"].as_str().unwrap();
    for line in [
        "push reserves a mutable borrow of p.new. all borrows p immutably. new borrows p.new immutably.",
        "push borrows p.new mutably until it returns. After that, p.old is still borrowed.",
        "p.new was borrowed mutably once push’s arguments were ready, on L36, so you can’t use all.",
    ] {
        assert!(svg.contains(line), "{line}");
    }
}

#[test]
fn field_grants_bind_all_arguments_before_changing_any_contents() {
    let cases = checked("72/side_by_side");
    let direct = inside(&cases, "direct");
    assert_eq!(
        direct["shared"]["writable"]["4"],
        json!([{"root":0,"path":[0],"since":0},{"root":0,"path":[1],"since":0}])
    );
    let h = inside(&cases, "split");
    let seen = &h["shared"]["contents"];
    assert_eq!(seen["8"], json!({"root":0,"path":[1],"since":7}));
    assert_eq!(seen["9"], json!({"root":0,"path":[0],"since":0}));
    assert_eq!(seen["12"], json!({"root":0,"path":[0],"since":11}));
    assert!(inside(&cases, "weaken")["shared"]["writable"].is_null());
}
