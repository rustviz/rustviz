//! In each pair the compiler has to decide the proposed edit for
//! the entire function. The reason on one visit can be a private
//! requirement even where that address was never passed.
use super::*;

fn path<'a>(rows: &'a [Value], name: &str, n: usize) -> &'a Value {
    let r = rows.iter().find(|r| r["name"] == name).unwrap();
    &r["values"]["Ok"][n]["value"]
}

#[test]
fn the_binding_and_a_private_temporary_have_different_inputs() {
    let rows = checked("119/other_assignment");
    let src = include_str!("119/other_assignment.rs");
    let edit = "let probe = b;";
    for i in 0..2 {
        let direct = path(&rows, "binding", i);
        let saved = path(&rows, "temporary", i);
        assert_eq!(direct["shared"]["results"]["15"], json!([12]));
        assert_eq!(saved["shared"]["results"]["16"], json!([13]));
        assert_eq!(
            gap(direct, 13)[1]["demands"][0]["by"]["Lifetime"]["slot"],
            5
        );
        assert!(gap(saved, 26)[1]["demands"].is_null());
    }
    check_edit(
        src,
        path(&rows, "binding", 0),
        13,
        1,
        "take",
        edit,
        &[("E0505", 13, 9)],
    );
    check_edit(src, path(&rows, "temporary", 0), 26, 1, "take", edit, &[]);
}

#[test]
fn both_literals_still_leave_a_lifetime_at_the_break() {
    let rows = checked("119/saved_place");
    let src = include_str!("119/saved_place.rs");
    let edit = "let probe = title;";
    let both = path(&rows, "quiet", 0);
    let end = &both["shared"]["ends"][0];
    assert_eq!(end["by"], json!({"Temporary":{"operand":9,"call":15}}));
    assert_eq!(end["after"], 14);
    assert_eq!(gap(both, 19)[0]["demands"][0]["by"], end["by"]);
    let actual = path(&rows, "quiet", 1);
    assert_eq!(
        gap(actual, 19)[0]["demands"][0]["by"],
        json!({"Argument":{"operand":11,"call":16}})
    );
    check_edit(src, both, 19, 0, "take", edit, &[("E0505", 19, 17)]);
    check_edit(src, both, 22, 0, "take", edit, &[]);
}

#[test]
fn a_switch_in_a_later_call_keeps_each_earlier_operand_until_its_own_call() {
    let rows = checked("119/inner_arguments");
    let source = include_str!("119/inner_arguments.rs");
    let deep = path(&rows, "last", 0);
    let slots = gap(deep, 26);
    assert_eq!(
        slots[0]["demands"],
        json!([{"issue":3, "by":{"Argument":{"operand":13,"call":24}}}])
    );
    assert_eq!(
        slots[1]["demands"][1],
        json!({"issue":8, "by":{"Argument":{"operand":14,"call":22}}})
    );
    // The same title goes on to show2 via the result of longest.
    let end = &deep["shared"]["ends"][1];
    assert_eq!(end["after"], 23);
    assert_eq!(end["by"], json!({"Argument":{"operand":22,"call":24}}));
    let change = "let probe = &mut name;";
    check_edit(
        source,
        deep,
        26,
        0,
        "exclusive",
        change,
        &[("E0502", 26, 22)],
    );
    check_edit(source, deep, 31, 0, "exclusive", change, &[]);

    let reserved = path(&rows, "incoming", 0);
    check_edit(source, reserved, 36, 0, "read", "let probe = &note;", &[]);
    check_edit(
        source,
        reserved,
        36,
        0,
        "exclusive",
        "let probe = &mut note;",
        &[("E0499", 36, 35)],
    );

    for visit in 0..2 {
        let scalar = path(&rows, "count", visit);
        let end = &scalar["shared"]["ends"][0];
        let at = end["after"].as_u64().unwrap() as usize;
        let events = &scalar["events"];
        assert_eq!(events[at - 1]["definition"], "number");
        assert_eq!(events[at]["call"], at + 1);
        assert_eq!(events[at + 1]["definition"], "read");
        assert_eq!(end["by"]["Argument"]["call"], at + 1);
    }
}

#[test]
fn three_obstacles_to_the_same_view_and_a_new_pointer() {
    let source = include_str!("119/moving_the_pointer.rs");
    let rows = checked("119/moving_the_pointer");
    let edit = "let probe = t;";
    for (name, row, issue, action, code, from) in [
        ("pointer", 10, 4, json!({"Move":9}), "E0505", 9),
        ("referent", 16, 4, json!({"Replace":10}), "E0506", 15),
        ("original", 22, 1, json!({"Move":9}), "E0505", 20),
    ] {
        let h = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"];
        let s = &h["shared"];
        assert_eq!(s["results"]["6"], json!([4]));
        assert_eq!(s["references"]["7"]["conflicts"], json!([[issue, action]]));
        // The borrow ended at the unused result, before the obstacle.
        assert!(s["ends"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["issue"] == 4 && e["after"] == 8));
        check_edit(source, h, row, 2, "read", edit, &[]);
        check_edit(source, h, row + 1, 2, "read", edit, &[(code, row, from)]);
    }

    let h = &rows.iter().find(|r| r["name"] == "rebound").unwrap()["values"]["Ok"];
    assert!(h["shared"]["references"]["8"]["lost"].is_null());
    check_edit(source, h, 30, 3, "read", edit, &[]);
    for v in 0..2 {
        check_edit(
            source,
            path(&rows, "maybe", v),
            37,
            4,
            "read",
            edit,
            &[("E0505", 36, 35)],
        );
    }
}
