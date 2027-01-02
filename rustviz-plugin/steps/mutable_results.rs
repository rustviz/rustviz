//! A caller learns a lifetime from the signature. Only the
//! callee's own drawing can identify what it reborrows.
use super::*;

fn returns_parameter(body: &Value, forwards: usize) {
    assert_eq!(body["decision"], "Inside");
    let h = &body["values"]["Ok"];
    let s = &h["shared"];
    let k = s["returned"].as_u64().unwrap() as usize;
    let events = h["events"].as_array().unwrap();
    assert_eq!(events[k]["op"], "Borrow");
    assert_eq!(
        events[k]["access"],
        json!({"kind":"Mutable","through":true})
    );
    assert_eq!(events[k]["source"]["slot"], 0);
    assert_eq!(events.last().unwrap()["op"], "Return");
    assert_eq!(events.last().unwrap()["input"]["From"], k);
    assert!(s.get("ends").is_none());
    let p = &body["proof"]["Ok"]["loans"];
    let key = k.to_string();
    let first = &p["issues"][&key];
    let chain = p["forwarded"][&key].as_array().unwrap();
    assert_eq!(chain.len(), forwards);
    let mut place = "0".to_owned();
    let mut region = &p["promise"][0];
    for loan in chain.iter().rev().chain([first]) {
        let r = one_definition(&p["reborrows"][&place]);
        assert_eq!(r["at"], loan["reserve"]);
        let edge = one_definition(&p["flows"][&place]).as_array().unwrap();
        assert_eq!(edge.len(), 3);
        assert_eq!(&edge[2], region);
        region = &edge[0];
        place = r["source"].as_u64().unwrap().to_string();
    }
    assert_eq!(place, "1");
    assert_eq!(
        *one_definition(&p["flows"][&place]),
        json!([p["promise"][1], region])
    );
}

#[test]
fn the_result_carries_the_loan_up_to_the_last_store() {
    let rows = checked("54/update_count");
    returns_parameter(&rows[0], 1);
    let h = &rows[1]["values"]["Ok"];
    let s = &h["shared"];
    assert_eq!(s["results"], json!({"3":[1]}));
    assert_eq!(s["references"]["4"]["origin"], json!({"Result":3}));
    assert_eq!(s["writable"]["3"], json!([{"root":0,"since":0}]));
    for op in ["6", "8"] {
        assert_eq!(s["contents"][op], json!({"root":1,"call":3,"since":4}));
    }
    assert_eq!(s["ends"][0]["after"], 8);
    assert_eq!(h["events"][8]["op"], "Store");
    let src = include_str!("54/update_count.rs");
    let copy = "let seen = count;";
    check_edit(src, h, 10, 0, "read", copy, &[("E0503", 10, 9)]);
    check_edit(src, h, 11, 0, "read", copy, &[]);
    check_edit(src, h, 11, 1, "through.write", "*c = 2;", &[]);
    check_edit(
        src,
        h,
        12,
        1,
        "through.write",
        "*c = 2;",
        &[("E0502", 11, 9)],
    );
}

#[test]
fn a_second_reborrow_keeps_the_loan_but_has_no_known_address() {
    let rows = checked("54/update_count");
    let src = include_str!("54/update_count.rs");
    for (i, first, holder, permission) in [(2, 15, "q", "through.read"), (3, 22, "view", "read")] {
        let h = &rows[i]["values"]["Ok"];
        let s = &h["shared"];
        assert_eq!(s["loans"]["6"]["parent"], 1);
        assert_eq!(s["contents"]["9"]["root"], 1);
        assert_eq!(s["references"]["7"]["ancestor"], 1);
        let copy = format!("let seen = *{holder};");
        check_edit(src, h, first + 3, 2, permission, &copy, &[]);
        check_edit(
            src,
            h,
            first + 4,
            2,
            permission,
            &copy,
            &[("E0503", first + 3, first)],
        );
    }
}

#[test]
fn the_caller_does_not_need_the_field_access_in_the_body() {
    let rows = checked("54/first_number");
    assert_eq!(rows[0]["decision"], "Outside");
    assert_eq!(rows[0]["written"]["Err"]["reason"], "Adjustment");
    assert_eq!(rows[1]["decision"], "Inside");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["contents"]["6"]["root"], 1);
    let src = include_str!("54/first_number.rs");
    let copy = "let pair = pair;";
    check_insertion(src, 14, copy, false, &[("E0505", 14, 13)]);
    check_insertion(src, 15, copy, true, &[]);
    check_edit(
        src,
        h,
        16,
        1,
        "through.write",
        "*left = 2;",
        &[("E0505", 15, 13)],
    );
}

#[test]
fn a_move_transfers_the_result_and_the_obligation() {
    let rows = checked("54/replace_label");
    returns_parameter(&rows[0], 2);
    let h = &rows[1]["values"]["Ok"];
    let s = &h["shared"];
    assert_eq!(s["references"]["8"]["origin"], json!({"Result":4}));
    assert_eq!(h["events"][11]["op"], "DropThrough");
    assert_eq!(h["events"][12]["op"], "Store");
    assert_eq!(s["contents"]["11"], json!({"root":1,"call":4,"since":5}));
    assert_eq!(s["contents"]["12"], s["contents"]["11"]);
    let src = include_str!("54/replace_label.rs");
    check_edit(
        src,
        h,
        13,
        1,
        "read",
        "let _ = &r;",
        &[("E0382", 13, 10), ("E0502", 12, 9)],
    );
}

#[test]
fn a_discarded_result_has_one_consumer_even_without_a_binding() {
    let rows = checked("54/unused_id");
    returns_parameter(&rows[0], 1);
    let h = &rows[1]["values"]["Ok"];
    let events = h["events"].as_array().unwrap();
    let unused = events
        .iter()
        .filter(|e| e["op"] == "Unused")
        .collect::<Vec<_>>();
    assert_eq!(unused.len(), 1);
    let call = unused[0]["value"].as_u64().unwrap() as usize;
    assert_eq!(events[call]["definition"], "id");
    assert_eq!(h["shared"]["results"][call.to_string()], json!([2]));
    assert_eq!(h["shared"]["ends"][0]["by"]["Argument"]["call"], call);
    let src = include_str!("54/unused_id.rs");
    check_edit(src, h, 10, 0, "exclusive", "let _ = &mut s;", &[]);
    let saved = &rows[2]["values"]["Ok"];
    check_edit(src, saved, 15, 0, "exclusive", "let _ = &mut s;", &[]);
    check_edit(
        src,
        saved,
        16,
        1,
        "read",
        "let _ = &p;",
        &[("E0505", 15, 14)],
    );
}
