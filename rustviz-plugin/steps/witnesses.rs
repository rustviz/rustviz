//! Check what the reader can learn from the compiler independently
//! of the proposed call and loss records.
use super::*;

#[test]
fn a_slice_of_a_field_still_needs_every_input_in_the_signature() {
    let src = include_str!("50/book_name.rs");
    let rows = checked("50/book_name");
    let h = &rows[2]["values"]["Ok"];
    check_edit(src, h, 16, 2, "read", "let check = copy;", &[]);
    check_edit(
        src,
        h,
        17,
        2,
        "read",
        "let check = copy;",
        &[("E0506", 16, 14)],
    );
    check_edit(src, h, 17, 0, "read", "let check = &book;", &[]);
    let src = include_str!("50/title_slice.rs");
    let rows = checked("50/title_slice");
    check_edit(
        src,
        &rows[0]["values"]["Ok"],
        7,
        0,
        "read",
        "let check = self;",
        &[],
    );
    check_edit(
        src,
        &rows[1]["values"]["Ok"],
        13,
        0,
        "read",
        "let again = c;",
        &[],
    );
    let src = include_str!("50/saved_name.rs");
    let rows = checked("50/saved_name");
    check_edit(
        src,
        &rows[0]["values"]["Ok"],
        9,
        1,
        "read",
        "let check = &label;",
        &[],
    );
    let h = &rows[1]["values"]["Ok"];
    check_edit(src, h, 19, 2, "read", "let check = view;", &[]);
    check_edit(
        src,
        h,
        20,
        2,
        "read",
        "let check = view;",
        &[("E0505", 19, 16)],
    );
    check_edit(
        src,
        h,
        20,
        1,
        "read",
        "let check = owner;",
        &[("E0505", 19, 16)],
    );
    let src = include_str!("50/choice_name.rs");
    let rows = checked("50/choice_name");
    let h = &rows[1]["values"]["Ok"];
    check_edit(src, h, 13, 2, "read", "let check = text;", &[]);
    check_edit(
        src,
        h,
        14,
        2,
        "read",
        "let check = text;",
        &[("E0506", 13, 12)],
    );
    check_edit(
        src,
        h,
        15,
        2,
        "read",
        "let check = text;",
        &[("E0506", 13, 12), ("E0505", 14, 12)],
    );
}

#[test]
fn the_final_return_keeps_the_loan_and_the_move_of_the_operand() {
    let src = include_str!("49/last_reference.rs");
    let rows = checked("49/last_reference");
    for (body, at) in [(0, 4), (1, 9), (2, 13)] {
        let h = &rows[body]["values"]["Ok"];
        check_edit(src, h, at, 0, "read", "let again = s;", &[]);
    }
    let h = &rows[3]["values"]["Ok"];
    check_edit(src, h, 19, 2, "read", "let again = copy;", &[]);
    check_edit(
        src,
        h,
        20,
        2,
        "read",
        "let again = copy;",
        &[("E0506", 19, 17)],
    );

    let src = include_str!("49/last_field.rs");
    let rows = checked("49/last_field");
    let h = &rows[2]["values"]["Ok"];
    check_edit(src, h, 22, 2, "read", "let copy = n;", &[]);
    check_edit(src, h, 23, 2, "read", "let copy = n;", &[("E0505", 22, 20)]);
    check_edit(src, h, 23, 3, "read", "let copy = x;", &[]);
    check_edit(src, h, 24, 3, "read", "let copy = x;", &[("E0505", 23, 21)]);

    let src = include_str!("49/last_owner.rs");
    let rows = checked("49/last_owner");
    let h = &rows[0]["values"]["Ok"];
    check_edit(src, h, 4, 0, "take", "let taken = s;", &[("E0382", 6, 4)]);
    check_edit(src, h, 4, 1, "take", "let taken = waiting;", &[]);
    check_edit(
        src,
        &rows[1]["values"]["Ok"],
        12,
        0,
        "read",
        "let copy = x;",
        &[],
    );
}

#[test]
fn a_result_can_still_be_read_during_the_arguments_of_a_mutable_call() {
    let src = include_str!("48/ready.rs");
    let rows = checked("48/ready");
    let h = &rows[1]["values"]["Ok"];
    check_edit(src, h, 8, 2, "read", "let earlier = r;", &[]);
    check_edit(src, h, 11, 2, "read", "let after = r;", &[("E0502", 7, 6)]);
    check_edit(
        src,
        h,
        12,
        2,
        "read",
        "let later = r;",
        &[("E0502", 7, 6), ("E0502", 11, 6)],
    );
    let src = include_str!("48/same_row.rs");
    let rows = checked("48/same_row");
    check_edit(
        src,
        &rows[0]["values"]["Ok"],
        6,
        1,
        "read",
        "let copy = old;",
        &[("E0502", 5, 4)],
    );
    let h = &rows[1]["values"]["Ok"];
    check_edit(
        src,
        h,
        12,
        1,
        "read",
        "let copy = view;",
        &[("E0502", 10, 9)],
    );
    check_edit(
        src,
        h,
        12,
        1,
        "assign",
        "view = \"new\"; let copy = view;",
        &[],
    );
    let src = include_str!("48/ready_values.rs");
    let rows = checked("48/ready_values");
    check_edit(
        src,
        &rows[0]["values"]["Ok"],
        8,
        1,
        "read",
        "let copy = before;",
        &[("E0502", 5, 4)],
    );
    let h = &rows[1]["values"]["Ok"];
    check_edit(src, h, 13, 2, "read", "let save = view;", &[]);
    check_edit(
        src,
        h,
        16,
        2,
        "read",
        "let save = view;",
        &[("E0502", 12, 11)],
    );
}

#[test]
fn a_call_and_a_binding_of_the_same_name_keep_the_original_loan() {
    for (example, src, body, row, slot, read, site) in [
        (
            "same_getter",
            include_str!("47/same_getter.rs"),
            1,
            13,
            2,
            "let again = copy;",
            10,
        ),
        (
            "same_slice",
            include_str!("47/same_slice.rs"),
            0,
            7,
            2,
            "let again = copy;",
            4,
        ),
    ] {
        let key = format!("47/{example}");
        let rows = checked(&key);
        let h = &rows[body]["values"]["Ok"];
        check_edit(src, h, row - 1, slot, "read", read, &[]);
        check_edit(src, h, row, slot, "read", read, &[("E0505", row - 1, site)]);
    }
}

#[test]
fn a_split_reassignment_is_reported_at_the_target() {
    let src = include_str!("46/split_assignment.rs");
    let items = checked("46/split_assignment");
    let text = &items[0]["values"]["Ok"];
    check_edit(src, text, 5, 1, "read", "let copy = r;", &[]);
    check_edit(src, text, 7, 1, "read", "let copy = r;", &[("E0506", 5, 4)]);
    check_edit(
        src,
        text,
        7,
        1,
        "read",
        "let saved = &r;",
        &[("E0506", 5, 4)],
    );
    check_edit(
        src,
        text,
        7,
        1,
        "exclusive",
        "let saved = &mut r;",
        &[("E0506", 5, 4)],
    );
    check_edit(src, text, 7, 1, "assign", "r = \"new\"; let copy = r;", &[]);
    let value = &items[1]["values"]["Ok"];
    check_edit(
        src,
        value,
        13,
        1,
        "read",
        "let copy = r;",
        &[("E0506", 11, 10)],
    );
}

#[test]
fn both_replacements_matter_even_after_the_first_loss() {
    let src = include_str!("46/split_inputs.rs");
    let items = checked("46/split_inputs");
    let h = &items[1]["values"]["Ok"];
    for (slot, read) in [(2, "r;"), (3, "copy;")] {
        check_edit(src, h, 8, slot, "read", read, &[]);
        check_edit(src, h, 10, slot, "read", read, &[("E0506", 8, 6)]);
        check_edit(
            src,
            h,
            12,
            slot,
            "read",
            read,
            &[("E0506", 8, 6), ("E0506", 10, 6)],
        );
    }
    check_edit(
        src,
        h,
        12,
        3,
        "assign",
        "copy = \"ok\"; let after = copy;",
        &[],
    );
}

#[test]
fn the_old_reference_can_be_unusable_while_a_new_assignment_is_allowed() {
    let src = include_str!("46/old_reference.rs");
    let rows = checked("46/old_reference");
    let first = &rows[0]["values"]["Ok"];
    check_edit(
        src,
        first,
        6,
        1,
        "read",
        "let saved = view;",
        &[("E0505", 5, 4)],
    );
    check_edit(
        src,
        first,
        6,
        1,
        "assign",
        "view = &t; let saved = view;",
        &[],
    );
    let second = &rows[1]["values"]["Ok"];
    check_edit(
        src,
        second,
        11,
        1,
        "read",
        "let saved = view;",
        &[("E0502", 10, 9)],
    );
    check_edit(
        src,
        second,
        11,
        1,
        "assign",
        "view = \"again\"; let saved = view;",
        &[],
    );
}

#[test]
fn moving_an_input_precedes_replacing_the_other_in_either_argument_order() {
    let src = include_str!("45/change_order.rs");
    let rows = checked("45/change_order");
    for (i, at, first, second) in [(1, 9, 3, 2), (2, 14, 2, 3)] {
        let h = &rows[i]["values"]["Ok"];
        let r = &h["shared"]["references"]["6"];
        assert_eq!(r["lost"], json!({"Move":8}));
        let conflicts = r["conflicts"].as_array().unwrap();
        assert_eq!(conflicts.len(), 2);
        assert!(conflicts.contains(&json!([first,{"Move":8}])));
        assert!(conflicts.contains(&json!([second,{"Replace":9}])));
        check_edit(src, h, at, 2, "read", "r;", &[]);
        check_edit(
            src,
            h,
            at + 1,
            2,
            "read",
            "r;",
            &[("E0506", at, at - 1), ("E0505", at, at - 1)],
        );
    }
}

#[test]
fn extending_a_returned_slice_can_cross_the_reservation() {
    let src = include_str!("45/kept_slice.rs");
    let rows = checked("45/kept_slice");
    let h = &rows[1]["values"]["Ok"];
    let refs = &h["shared"]["references"];
    assert_eq!(h["shared"]["slices"], json!([2, 3]));
    assert_eq!(refs["9"]["lost"], json!({"Activation":16}));
    assert_eq!(h["events"][15]["row"], 11);
    assert_eq!(refs["13"]["lost"], Value::Null);
    check_edit(src, h, 9, 3, "read", "let still = copy;", &[]);
    check_edit(
        src,
        h,
        12,
        3,
        "read",
        "let later = copy;",
        &[("E0502", 8, 6)],
    );
    check_edit(
        src,
        h,
        13,
        2,
        "read",
        "let later = r;",
        &[("E0502", 8, 6), ("E0502", 12, 6)],
    );
}

#[test]
fn a_new_view_starts_a_new_search_on_the_same_string() {
    let src = include_str!("45/second_view.rs");
    let rows = checked("45/second_view");
    let h = &rows[2]["values"]["Ok"];
    let refs = &h["shared"]["references"];
    for id in ["4", "7"] {
        assert_eq!(refs[id]["conflicts"], json!([[1,{"Borrow":9}]]));
    }
    for id in ["15", "18"] {
        assert_eq!(refs[id]["conflicts"], json!([[12,{"Activation":26}]]));
    }
    check_edit(src, h, 11, 2, "read", "let saved = b;", &[("E0502", 10, 8)]);
    check_edit(src, h, 13, 4, "read", "let saved = copy;", &[]);
    check_edit(
        src,
        h,
        14,
        4,
        "read",
        "let saved = copy;",
        &[("E0502", 13, 11)],
    );
}

#[test]
fn two_owners_can_close_at_the_same_brace() {
    let src = include_str!("45/closed_pair.rs");
    let rows = checked("45/closed_pair");
    let h = &rows[1]["values"]["Ok"];
    for v in ["10", "12"] {
        let r = &h["shared"]["references"][v];
        assert_eq!(r["conflicts"], json!([[6,{"Close":2}],[7,{"Close":3}]]));
        assert_eq!(r["lost"], json!({"Close":3}));
    }
    check_edit(src, h, 13, 0, "read", "let saved = r;", &[]);
    check_edit(
        src,
        h,
        14,
        1,
        "read",
        "let saved = copy;",
        &[("E0597", 11, 9), ("E0597", 11, 10)],
    );
}

#[test]
fn each_saved_copy_has_its_own_last_use() {
    let rows = checked("44/two_holders");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let src = include_str!("44/two_holders.rs");
    let h = &rows[1]["values"]["Ok"];
    let demand = |slot, receipt| json!({"issue":1,"by":{"Named":{"slot":slot,"receipt":receipt}}});
    assert_eq!(gap(h, 11)[0]["demands"], json!([demand(1, 4)]));
    assert_eq!(
        gap(h, 12)[0]["demands"],
        json!([demand(1, 4), demand(2, 7)])
    );
    assert_eq!(gap(h, 13)[0]["demands"], json!([demand(2, 7)]));
    assert_eq!(
        h["shared"]["ends"],
        json!([{"issue":1,"after":14,"by":{"Named":{"slot":4,"receipt":13}}}])
    );
    for (i, start, stop) in [(1, 10, 14), (2, 17, 19)] {
        let h = &rows[i]["values"]["Ok"];
        for row in start..=stop {
            let deny = [("E0502", row, start)];
            check_edit(
                src,
                h,
                row,
                0,
                "exclusive",
                "let _ = &mut b;",
                if row == start || row == stop {
                    &[]
                } else {
                    &deny
                },
            );
        }
    }
    let saved = &rows[2];
    let same = &rows[3];
    for r in [saved, same] {
        let h = &r["values"]["Ok"];
        assert_eq!(
            h["shared"]["ends"],
            json!([{"issue":1,"after":8,"by":{"Named":{"slot":2,"receipt":7}}}])
        );
        assert_eq!(h["events"][8]["op"], "Inspect");
        assert_eq!(
            r["proof"]["Ok"]["loans"]["ends"],
            json!([{"issue":1,"after":[1,4],"before":[1,5]}])
        );
    }
}

#[test]
fn each_of_two_waiting_arguments_has_its_own_local() {
    let rows = checked("44/waiting_pair");
    let src = include_str!("44/waiting_pair.rs");
    for (i, first, end, borrow) in [(1, 12, 14, 10), (2, 19, 22, 17)] {
        let h = &rows[i]["values"]["Ok"];
        let proof = &rows[i]["proof"]["Ok"]["loans"];
        let pending = gap(h, first)[0]["demands"].as_array().unwrap();
        let arg = |operand| json!({"issue":1,"by":{"Argument":{"operand":operand,"call":7}}});
        assert_eq!(pending.len(), 1 + i);
        assert_eq!(&pending[i - 1..], &[arg(4), arg(5)]);
        assert_eq!(proof["arguments"], json!({"4":4,"5":5}));
        if i == 2 {
            assert_eq!(
                pending[0],
                json!({"issue":1,"by":{"Named":{"slot":1,"receipt":2}}})
            );
        } else {
            assert_eq!(h["shared"]["ends"][0]["after"], 6);
            assert_eq!(proof["ends"][0]["after"], proof["formals"][1]["at"]);
        }
        for row in first..=end {
            let deny = [("E0505", row, borrow)];
            check_edit(
                src,
                h,
                row,
                0,
                "take",
                "let other = t;",
                if row == end { &[] } else { &deny },
            );
        }
    }
}

#[test]
fn copies_and_conversions_follow_the_actual_operand() {
    let rows = checked("44/two_views");
    let shared = &rows[0]["values"]["Ok"]["shared"];
    for (k, origin) in [
        ("5", json!({"Result":4})),
        ("10", json!({"Result":9})),
        ("13", json!({"Result":4})),
        ("15", json!("Literal")),
    ] {
        assert_eq!(shared["references"][k]["origin"], origin);
    }
    assert_eq!(shared["results"], json!({"4":[],"9":[]}));
    let rows = checked("44/holder_result");
    let h = &rows[1]["values"]["Ok"];
    let proof = &rows[1]["proof"]["Ok"]["loans"];
    assert_eq!(h["shared"]["slices"], json!([7, 8]));
    assert_eq!(h["shared"]["results"]["10"], json!([1]));
    assert_eq!(h["shared"]["arguments"]["16"]["issues"], json!([16, 1]));
    assert_eq!(proof["ends"][0]["after"], proof["formatting"][0]["sink"]);
    assert_eq!(proof["ends"][0]["before"], proof["ends"][1]["before"]);
    for row in [8, 9, 11, 12, 13] {
        let deny = [("E0502", row, 6)];
        check_edit(
            include_str!("44/holder_result.rs"),
            h,
            row,
            0,
            "exclusive",
            "let _ = &mut s;",
            if row == 13 { &[] } else { &deny },
        );
    }
}

#[test]
fn shared_inputs_can_have_two_distinct_reborrows_and_one_formal() {
    let rows = checked("40/tied_inputs");
    assert_eq!(
        ledger(&rows),
        [
            ("tied", "Inside"),
            ("through", "Inside"),
            ("S::f", "Inside"),
            ("paths", "Inside")
        ]
    );
    let evidence = &rows[1]["proof"]["Ok"]["loans"];
    let fs = &evidence["formals"];
    let h = &rows[1]["values"]["Ok"];
    for (i, call) in [(0usize, 4), (2, 8)] {
        assert_ne!(fs[i]["local"], fs[i + 1]["local"]);
        assert_eq!(fs[i]["region"], fs[i + 1]["region"]);
        for k in [i, i + 1] {
            assert_eq!(fs[k]["call"], call);
            assert_eq!(evidence["ends"][k]["after"], fs[k]["at"]);
            assert_eq!(evidence["ends"][k]["before"], json!([i / 2 + 1, 0]));
            assert_eq!(h["shared"]["ends"][k]["by"]["Argument"]["call"], call);
        }
    }
    assert_ne!(fs[0]["region"], fs[2]["region"]);
    for row in [6, 7, 8] {
        let write = gap(h, row)[0]["through"]["write"].as_bool().unwrap();
        check_insertion(include_str!("40/tied_inputs.rs"), row, "*r=0;", write, &[]);
    }

    let apps = rows[3]["proof"]["Ok"]["loans"]["instances"]
        .as_array()
        .unwrap();
    assert_eq!(apps.len(), 2);
    for app in apps {
        assert_eq!(app["early"], json!([app["result"]]));
        assert_eq!(app["annotation"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn elision_can_leave_a_closed_qualifier_in_the_annotation() {
    let rows = membership(
        "qualifiers",
        r#"
struct S;
type P<'a> = S;
impl S { fn f<'a:'a>() -> &'a str { "" } }
fn inferred() { P::f(); }
fn explicit() { P::<'_>::f(); }
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("S::f", "Inside"),
            ("inferred", "Inside"),
            ("explicit", "Outside")
        ]
    );
}

#[test]
fn one_saved_argument_can_still_require_two_loans_when_another_carries_one() {
    let rows = checked("40/several_routes");
    let h = &rows[2]["values"]["Ok"];
    let a = &h["shared"]["arguments"];
    assert_eq!(a["14"], json!({"call":17,"issues":[2,5]}));
    assert_eq!(a["15"], json!({"call":17,"issues":[5]}));
    assert_eq!(h["shared"]["results"]["17"], json!([5]));
}

#[test]
fn losing_the_second_input_first_blocks_the_original_and_the_copy() {
    let rows = checked("40/first_loss");
    let h = &rows[1]["values"]["Ok"];
    let src = include_str!("40/first_loss.rs");
    for (receipt, slot, read) in [("6", 2, "r;"), ("9", 3, "copy;")] {
        let r = &h["shared"]["references"][receipt];
        assert_eq!(
            r["conflicts"],
            json!([[2,{"Activation":16}],[3,{"Activation":13}]])
        );
        assert_eq!(r["lost"], json!({"Activation":13}));
        check_edit(src, h, 8, slot, "read", read, &[]);
        check_edit(
            src,
            h,
            9,
            slot,
            "read",
            read,
            &[("E0502", 8, 6), ("E0502", 8, 6)],
        );
    }
}
