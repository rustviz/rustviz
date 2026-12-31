//! Check what the reader can learn from the compiler independently
//! of the proposed call and loss records.
use super::*;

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
