//! Inspect checked places even when the corresponding field has
//! no line. Check the edit against the entire unchanged continuation.
use super::*;

#[test]
fn one_hole_with_two_different_continuations() {
    let records = checked("61/letters");
    let src = include_str!("61/letters.rs");
    let h = &records[0]["values"]["Ok"];
    let replace = "p = Letter { name:String::new(), note:String::new() };";
    for at in [11, 12] {
        check_edit(
            src,
            h,
            at,
            0,
            "fields.1.assign",
            "p.note=String::new();",
            &[],
        );
        check_edit(src, h, at, 0, "fields.0.read", "let k=&p.name;", &[]);
        check_edit(src, h, at, 0, "read", "let k=&p;", &[("E0382", at, 10)]);
    }
    for (key, stmt, code) in [
        ("fields.0.exclusive", "let k=&mut p.name;", "E0502"),
        ("fields.0.take", "let k=p.name;", "E0505"),
        ("assign", replace, "E0506"),
    ] {
        check_edit(src, h, 11, 0, key, stmt, &[(code, 11, 9)]);
        check_edit(src, h, 12, 0, key, stmt, &[]);
    }
    let every = &records[1]["values"]["Ok"];
    let empty = gap(every, 17);
    assert_eq!(empty[0]["state"], json!({"Partial":0}));
    assert!(empty[0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["assign"] == true && c["read"] == false));
    check_edit(
        src,
        every,
        17,
        0,
        "fields.0.assign",
        "p.name=String::new();",
        &[],
    );
    let gone = &records[2]["values"]["Ok"];
    assert_eq!(gap(gone, 21)[0]["fields"][0]["assign"], false);
    check_edit(
        src,
        gone,
        21,
        0,
        "fields.0.assign",
        "p.name=String::new();",
        &[("E0382", 21, 20)],
    );
}

#[test]
fn a_print_has_an_address_in_the_middle_of_an_argument() {
    let records = checked("61/evaluating");
    let src = include_str!("61/evaluating.rs");
    let h = &records[2]["values"]["Ok"];
    // The later move prevents a second take. The age loan on
    // its own does not prevent a short exclusive borrow of name.
    check_edit(
        src,
        h,
        14,
        0,
        "fields.0.exclusive",
        "let k=&mut p.name;",
        &[],
    );
    check_edit(
        src,
        h,
        14,
        0,
        "fields.0.take",
        "let k=p.name;",
        &[("E0382", 15, 14)],
    );
    check_edit(
        src,
        h,
        14,
        0,
        "fields.1.exclusive",
        "let k=&mut p.age;",
        &[("E0502", 14, 13)],
    );
    check_edit(src, h, 14, 0, "fields.2.take", "let k=p.email;", &[]);
    check_edit(
        src,
        h,
        15,
        0,
        "fields.0.assign",
        "p.name=String::new();",
        &[],
    );
    check_edit(
        src,
        h,
        17,
        0,
        "fields.1.exclusive",
        "let k=&mut p.age;",
        &[],
    );
    for (at, borrowed) in [(14, true), (15, true), (17, false)] {
        let owner = &gap(h, at)[0];
        let fields = &owner["fields"];
        assert!(fields[0]["demands"].is_null() && fields[2]["demands"].is_null());
        assert_eq!(fields[1]["demands"], owner["demands"]);
        assert_eq!(fields[1]["demands"].is_array(), borrowed);
    }
    assert_eq!(
        records[9]["written"]["Err"]["reason"],
        json!({"FieldUse":"Packed"})
    );
    assert_eq!(
        records[10]["written"]["Err"]["reason"],
        json!({"FieldUse":"Base"})
    );
}

#[test]
fn a_replacement_can_cost_the_last_reader_even_without_dropping_anything() {
    let records = checked("61/people");
    for (i, line, op) in [(8, 57, "Write"), (9, 64, "Drop")] {
        let h = &records[i]["values"]["Ok"];
        let at = gap(h, line + 1)[2]["invalid"]["Replace"].as_u64().unwrap() as usize;
        let conflict = &h["events"][at];
        assert_eq!(conflict["op"], op);
        assert_eq!(conflict["row"], line);
        if op == "Drop" {
            assert_eq!(
                h["parts"]["drops"][at.to_string()],
                json!([{"index":2,"receipt":0}])
            );
        }
        check_edit(
            include_str!("61/people.rs"),
            h,
            line + 1,
            2,
            "read",
            "let k=r;",
            &[("E0506", line, line - 2)],
        );
    }
}

#[test]
fn count_every_child_even_when_there_are_no_projections() {
    let records = checked("61/records");
    // Tag adds a numbered child under each occurrence, even in
    // untouched. Check its position among the later siblings too.
    for (n, fields) in [
        (0, &["title", "note", "r#type", "r#type.0", "count"][..]),
        (2, &["name", "secret"][..]),
        (5, &["first", "tag", "tag.0", "second", "spare"][..]),
    ] {
        let members = records[n]["written"]["Ok"]["bindings"][0]["members"]
            .as_array()
            .unwrap();
        assert_eq!(
            members
                .iter()
                .map(|m| m["name"].as_str().unwrap())
                .collect::<Vec<_>>(),
            fields
        );
        let h = &records[n]["values"]["Ok"];
        assert_eq!(
            h["parts"]["exit"]["0"].as_array().unwrap().len(),
            fields.len()
        );
        assert_eq!(
            h["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["op"] == "Drop" && e["cause"] == json!({"Exit":0}))
                .count(),
            1
        );
    }
    let h = &records[2]["values"]["Ok"];
    let entry = &gap(h, 26)[0];
    assert_eq!(entry["read"], true);
    assert_eq!(entry["fields"][0]["read"], true);
    assert_eq!(entry["fields"][1]["read"], false);
    assert_eq!(entry["fields"][1]["take"], false);
}

#[test]
fn the_print_can_use_the_field_through_a_saved_pointer() {
    let src = include_str!("61/evaluating.rs");
    let rows = checked("61/evaluating");
    for (name, at, after, grant) in [
        ("pointer", 88, 89, 86),
        ("both_paths", 95, 96, 93),
        ("through_copy", 103, 106, 100),
    ] {
        let h = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"];
        check_edit(
            src,
            h,
            at,
            0,
            "fields.0.exclusive",
            "let k = &mut p.name;",
            &[("E0502", at, grant)],
        );
        check_edit(
            src,
            h,
            after,
            0,
            "fields.0.exclusive",
            "let k = &mut p.name;",
            &[],
        );
        let a = &gap(h, at)[0];
        assert_eq!(a["fields"][1]["assign"], true);
        assert_eq!(a["fields"][0]["demands"], a["demands"]);
    }
}

#[test]
fn an_empty_owner_cannot_supply_a_field_even_before_type_inference() {
    let rows = checked("61/records");
    for (n, at, why) in [(8, 71, ("E0282", 70, 71)), (9, 79, ("E0381", 79, 78))] {
        let h = &rows[n]["values"]["Ok"];
        let src = include_str!("61/records.rs");
        check_edit(src, h, at, 1, "fields.1.read", "let _ = &p.y;", &[why]);
        check_edit(src, h, at + 2, 1, "fields.1.read", "let _ = &p.y;", &[]);
    }
}
