//! The name, the value reaching a call and the objects still
//! restricted on account of that value can change at different dates.
use super::*;

#[test]
fn the_second_call_uses_the_old_title_and_adds_an_input() {
    let rows = checked("68/old_title");
    let cases = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    for (arm, p) in cases.iter().enumerate() {
        let h = &p["value"];
        let s = &h["shared"];
        assert_eq!(s["results"]["7"], json!([4, 5]));
        let receipt = gap(h, 12)[4]["state"]["Full"].as_u64().unwrap();
        if arm == 0 {
            assert_eq!(receipt, 15);
            assert_eq!(h["events"][11]["receipt"], 8);
            assert_eq!(h["events"][14]["args"][0]["From"], 11);
            assert_eq!(s["results"]["14"], json!([4, 5, 12]));
            assert_eq!(s["references"]["15"]["origin"], json!({"Result":14}));
        } else {
            assert_eq!(receipt, 8);
            assert_eq!(s["references"].as_object().unwrap().len(), 1);
        }
    }
}

#[test]
fn two_installations_in_one_place_have_separate_contents() {
    let rows = checked("68/two_calls");
    let scores = &rows[1];
    let h = &scores["values"]["Ok"];
    let s = &h["shared"];
    assert_eq!(s["references"]["10"]["origin"], json!({"Result":6}));
    assert_eq!(s["references"]["16"]["origin"], json!({"Result":15}));
    assert_eq!(h["events"][17]["receipt"], 10);
    assert_eq!(h["events"][19]["receipt"], 16);
    assert_eq!(s["contents"]["17"], json!({"root":3,"since":7}));
    assert_eq!(s["contents"]["19"], json!({"root":3,"since":16}));
    let [early, late] = scores["proof"]["Ok"]["loans"]["flows"]["4"]
        .as_array()
        .unwrap()
        .as_slice()
    else {
        panic!()
    };
    assert_ne!(early[0], late[0]);
    assert_eq!(early[1], late[1]);
}

#[test]
fn a_saved_copy_and_the_reassigned_input_return_different_values() {
    let rows = checked("68/two_names");
    assert_eq!(rows.len(), 2);
    for (r, k, slot) in [(&rows[0], 3, 1), (&rows[1], 3, 0)] {
        let h = &r["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        let [.., read, result, close] = events.as_slice() else {
            panic!("missing final transfer")
        };
        assert_eq!(close["op"], "Retire");
        assert_eq!(close["slot"], 0);
        assert_eq!(result["op"], "Return");
        assert_eq!(read["op"], "Read");
        assert_eq!(read["receipt"], k);
        assert_eq!(
            h["shared"]["references"][k.to_string()]["origin"],
            json!({"Parameter":slot})
        );
        let p = &r["proof"]["Ok"]["loans"];
        let [first, later] = p["flows"]["1"].as_array().unwrap().as_slice() else {
            panic!()
        };
        assert_eq!(first[0], p["promise"][1]);
        assert_eq!(first[1], later[1]);
        assert_ne!(first[0], later[0]);
    }
}

#[test]
fn moving_the_push_before_the_last_use_of_pen_is_rejected() {
    let rows = checked("68/new_pen");
    let h = &rows[0]["values"]["Ok"];
    let shared = &h["shared"];
    assert_eq!(
        shared["ends"][0],
        json!({
            "issue":5, "after":11, "by":{"Replaced":{"slot":2,"last":13}}
        })
    );
    assert_eq!(shared["writable"]["17"], json!([{"root":1,"since":1}]));
    assert_eq!(shared["writable"]["20"], json!([{"root":0,"since":0}]));
    let src = include_str!("68/new_pen.rs");
    check_edit(
        src,
        h,
        9,
        0,
        "exclusive",
        "a.push('!');",
        &[("E0499", 9, 4)],
    );
    check_edit(src, h, 10, 0, "exclusive", "a.push('!');", &[]);
    check_edit(src, h, 7, 2, "through.write", "pen.push('?');", &[]);
    // Reverse just the two pushes. Both the first loan and the
    // final demand must be visible in the diagnostic.
    let changed = src.replace(
        "pen.push('?');\n    a.push('!');",
        "a.push('!');\n    pen.push('?');",
    );
    let errors = compiler_errors(&changed);
    let [error] = errors.as_slice() else {
        panic!("expected the conflict on a")
    };
    assert_eq!(error["code"]["code"], "E0499");
    let spans = error["spans"].as_array().unwrap();
    for (line, primary) in [(4, false), (9, true), (10, false)] {
        assert!(spans
            .iter()
            .any(|s| s["line_start"] == line && s["is_primary"] == primary));
    }
}

#[test]
fn a_reassignable_input_can_lend_its_reference_to_the_caller() {
    let d = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = d.path().join("outgoing.rs");
    std::fs::write(&file,"#![allow(unused)]\n\nfn lend(mut p: &mut i32) -> &mut i32 {\n    p\n}\n\nfn text(mut p: &mut String) -> &str {\n    p.as_str()\n}\n").unwrap();
    let rows = trace_path("checked", "outgoing", &file);
    assert_eq!(rows.len(), 2);
    for r in rows {
        let h = &r["values"]["Ok"];
        assert!(h["shared"]["returned"].is_number());
        assert!(h["shared"].get("ends").is_none());
        let [.., result, close] = h["events"].as_array().unwrap().as_slice() else {
            panic!("missing result or parameter boundary")
        };
        assert_eq!(result["op"], "Return");
        assert_eq!(close["op"], "Retire");
        assert_eq!(close["slot"], 0);
        assert!(r["proof"]["Ok"]["loans"].get("ends").is_none());
    }
    let page = output("page", "outgoing", &file);
    assert!(page["timeline_panel"].is_string());
}
