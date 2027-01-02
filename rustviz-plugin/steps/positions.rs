//! Positional fields occupy ordinary steps of a projection.
use super::*;

fn records(file: &str) -> Vec<Value> {
    let rows = checked(file);
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let page = page::draw(file);
    let drawings = page["inventory"].as_array().unwrap();
    assert_eq!(drawings.len(), rows.len());
    assert!(drawings.iter().all(|f| f["drawn"] == true), "{drawings:?}");
    rows
}

fn history<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
}

#[test]
fn numbered_fields_have_siblings_and_a_containing_value() {
    let src = include_str!("positions/parcel.rs");
    let rows = records("positions/parcel");
    let h = history(&rows, "send");
    let street = &h["events"][1]["field"];
    assert_eq!(street["path"], json!([0, 0]));
    assert!(street["definition"].is_null());
    check_edit(
        src,
        h,
        13,
        0,
        "fields.1.assign",
        "parcel.address.0 = String::new();",
        &[],
    );
    check_edit(
        src,
        h,
        13,
        0,
        "fields.0.read",
        "let q = &parcel.address;",
        &[("E0382", 13, 11)],
    );
    check_edit(
        src,
        h,
        14,
        0,
        "fields.0.exclusive",
        "let q = &mut parcel.address;",
        &[("E0502", 14, 12)],
    );
    let s = history(&rows, "return_to_sender");
    let drops = s["parts"]["drops"].as_object().unwrap();
    assert!(
        drops
            .values()
            .any(|v| *v == json!([{"index":2,"receipt":0}])),
        "{drops:?}"
    );
}

#[test]
fn a_tuple_struct_field_has_a_declaration_and_a_tuple_position_has_no_definition() {
    let rows = records("positions/labels_by_number");
    let e = &history(&rows, "open")["events"][1]["field"];
    assert_eq!(e["path"], json!([1, 0]));
    assert!(e["definition"].is_null());
    let e = &history(&rows, "Label::number")["events"][1]["field"];
    assert_eq!(e["path"], json!([1]));
    assert!(e["definition"].is_number());
    let rows = checked("73/receiving");
    assert_eq!(
        history(&rows, "Number::field")["events"][1]["field"]["path"],
        json!([0])
    );
}

#[test]
fn a_float_token_can_contribute_two_distinct_selectors() {
    let src = include_str!("positions/corners.rs");
    let rows = records("positions/corners");
    for (name, parts) in [
        ("width", ["1", "0"]),
        ("ten", ["0", "10"]),
        ("separated", ["0", "1"]),
    ] {
        let path = &history(&rows, name)["events"][1]["field"];
        let at = |t: &Value| {
            &src[t["start"].as_u64().unwrap() as usize..t["end"].as_u64().unwrap() as usize]
        };
        assert_eq!([at(&path["prefix"][0]), at(&path["token"])], parts);
        assert_eq!(path["spelling"], parts.join("."));
    }
}

#[test]
fn moving_a_tuple_position_requires_its_parent_to_be_installed_for_a_later_store() {
    let src = include_str!("positions/numbers_owed.rs");
    let rows = records("positions/numbers_owed");
    let assign = "book.0.0 = String::new();";
    check_edit(
        src,
        history(&rows, "whole"),
        7,
        0,
        "fields.1.assign",
        assign,
        &[("E0382", 7, 6)],
    );
    check_edit(
        src,
        history(&rows, "separate"),
        14,
        0,
        "fields.1.assign",
        assign,
        &[],
    );
}

#[test]
fn the_kind_of_base_and_the_visibility_of_tuple_fields_are_independent() {
    let rows = checked("positions/number_limits");
    let members = rows[0]["written"]["Ok"]["bindings"][0]["members"]
        .as_array()
        .unwrap();
    assert_eq!(
        members
            .iter()
            .map(|m| m["visible"].as_bool().unwrap())
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    for (r, why) in rows[1..4].iter().zip(["Temporary", "Through", "Packed"]) {
        assert_eq!(r["decision"], "Outside");
        assert_eq!(r["written"]["Err"]["reason"], json!({"FieldUse":why}));
    }
    assert_eq!(rows[4]["decision"], "Inside");
    let page = page::draw("positions/number_limits");
    assert_eq!(page["inventory"][0]["drawn"], true);
    assert_eq!(page["inventory"][4]["drawn"], true);
}
