//! Interactions between shared results, mutable calls, and choices.
use super::*;

#[test]
fn an_earlier_activation_wins_even_when_its_argument_was_second() {
    let rows = checked("36/two_changes");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["results"]["5"], json!([2, 3]));
    for receipt in ["6", "9"] {
        let r = &h["shared"]["references"][receipt];
        assert_eq!(
            r["conflicts"],
            json!([[2,{"Borrow":17}], [3,{"Activation":16}]])
        );
        assert_eq!(r["lost"], json!({"Activation":16}));
    }
    for slot in [2, 3] {
        assert!(gap(h, 13)[slot]["invalid"].is_null());
        assert_eq!(gap(h, 14)[slot]["invalid"], json!({"Activation":16}));
    }
    let same = &rows[3]["values"]["Ok"];
    assert_eq!(same["shared"]["results"]["4"], json!([1, 2]));
    assert_eq!(
        same["shared"]["references"]["8"]["conflicts"],
        json!([[1,{"Borrow":10}],[2,{"Borrow":10}]])
    );
}

#[test]
fn a_call_without_a_reference_still_has_obligations_on_its_own_arm() {
    let rows = checked("36/choose_then_borrow");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let choose = &rows[1];
    assert_eq!(
        choose["written"]["Ok"]["interfaces"],
        choose["lowered"]["Ok"]["interfaces"]
    );
    let visits = choose["proof"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 3);
    for (arm, p) in visits.iter().enumerate() {
        assert_eq!(p["via"][0]["arm"], arm);
        let loans = &p["value"]["loans"];
        assert_eq!(loans["assumptions"], json!([[1, 2]]));
        assert_eq!(loans["issues"], json!({}));
        if arm == 0 {
            let [app] = loans["instances"].as_array().unwrap().as_slice() else {
                panic!("fresh occurs just once")
            };
            assert_eq!(app["call"], 4);
            assert_eq!(app["early"].as_array().unwrap().len(), 2);
            assert_eq!(app["outlives"], json!([app["early"]]));
        } else {
            assert!(loans.get("instances").is_none());
        }
    }
    let h = &rows[3]["values"]["Ok"];
    assert_eq!(
        h["shared"]["references"]["9"]["lost"],
        json!({"Activation":16})
    );
}

#[test]
fn borrowing_and_control_flow_have_separate_boundaries() {
    let rows = checked("36/separate");
    assert_eq!(
        ledger(&rows),
        [
            ("shared", "Inside"),
            ("from_mutable", "Inside"),
            ("escapes", "Inside"),
            ("together", "Outside"),
            ("read", "Inside"),
            ("across", "Inside"),
            ("ends_here", "Inside")
        ]
    );
    assert_eq!(rows[2]["values"]["Ok"]["shared"]["returned"], 1);
    assert_eq!(rows[3]["written"]["Err"]["reason"], "Generic");
    // The call keeps the issue on the first path. Entering the
    // missing else releases it before any other use on the second.
    let visits = rows[5]["values"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 2);
    let carried = &visits[0]["value"]["shared"]["ends"][0];
    let leaving = &visits[1]["value"]["shared"]["ends"][0];
    assert_eq!(carried["issue"], leaving["issue"]);
    assert_eq!(carried["by"]["Argument"]["call"], 8);
    assert_eq!(leaving["turn"], 0);
    assert_eq!(leaving["departed"][0]["slot"], 2);
    assert_eq!(leaving["departed"][0]["uses"][0]["first"], 18);

    let h = &rows[6]["values"]["Ok"];
    assert_eq!(
        h["events"][1]["access"],
        json!({"kind":"Shared","through":true})
    );
    assert_eq!(
        h["events"][4]["access"],
        json!({"kind":"Reserved","through":true})
    );
}

#[test]
fn a_shared_call_result_can_supply_a_slice_during_a_reservation() {
    let rows = checked("36/during_push");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["slices"], json!([10]));
    for row in [9, 10] {
        let value = &gap(h, row)[0];
        assert_eq!(value["read"], true);
        assert_eq!(value["exclusive"], false);
        let ids = value["demands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["issue"].as_u64().unwrap());
        assert!(ids.eq([1, 6]));
    }
    assert_eq!(gap(h, 11)[0]["demands"].as_array().unwrap().len(), 1);
    assert_eq!(gap(h, 11)[1]["read"], true);
    assert_eq!(gap(h, 13)[1]["invalid"], json!({"Activation":14}));
    assert!(h["shared"]["references"]["8"]["lost"].is_null());
    let second = &rows[3]["values"]["Ok"];
    assert_eq!(second["shared"]["slices"], json!([3, 14]));
    assert_eq!(
        second["shared"]["references"]["4"]["lost"],
        json!({"Activation":11})
    );
    assert!(second["shared"]["references"]["15"]["lost"].is_null());
}

#[test]
fn a_result_has_a_supplier_but_does_not_choose_an_input_place() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("choose.rs");
    std::fs::write(
        &file,
        r#"#![allow(unused)]
fn pick<'a>(x: &'a u8, y: &'a u8) -> &'a u8 { x }
fn first(x: u8, y: u8) {
    let r = pick(&x, &y);
    let q = r;
    let n = *q;
}
fn saved(x: u8, y: u8) {
    let r = pick(&x, &y);
    let q = r;
    let p = &x;
    let n = *p;
}
fn forward(x: &String) -> &String { x }
fn through(p: &mut String) {
    let r = &*p;
    let q = r;
    let s = forward(q);
}
fn direct(p: &mut String) {
    let r = &*p;
    let q = r;
    let n = q.len();
}
fn distinct(p: &mut String, name: String) {
    let r = &*p;
    let q = &name;
    let s = forward(q);
    let n = r.len();
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "choose", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("pick", "Inside"),
            ("first", "Inside"),
            ("saved", "Inside"),
            ("forward", "Inside"),
            ("through", "Inside"),
            ("direct", "Inside"),
            ("distinct", "Inside"),
        ]
    );
    let page = output("page", "choose", &file);
    assert_eq!(page["inventory"][1]["drawn"], true);
    let required = &rows[4]["values"]["Ok"]["shared"]["results"];
    assert_eq!(
        required.as_object().unwrap().values().next(),
        Some(&json!([1]))
    );
    assert_eq!(page["inventory"][4]["drawn"], true);
}

#[test]
fn a_result_keeps_the_whole_input_and_the_date_of_its_call() {
    let rows = checked("51/grouped_inputs");
    let title = &rows[1]["values"]["Ok"];
    let site = &title["events"][3]["requires"][0]["site"];
    assert_eq!(site["first"], 7);
    assert_eq!(site["last"], 9);
    let text = include_str!("51/grouped_inputs.rs");
    let start = site["start"].as_u64().unwrap() as usize;
    let end = site["end"].as_u64().unwrap() as usize;
    assert_eq!(&text[start..end], "(\n            &book\n        )");
    for (r, k, supplied, date) in [(&rows[1], 5usize, 9, 10), (&rows[2], 8, 17, 18)] {
        let h = &r["values"]["Ok"];
        assert_eq!(h["shared"]["ends"][0]["after"], k);
        assert_eq!(h["events"][k]["op"], "Inspect");
        assert_eq!(h["events"][k - 1]["row"], supplied);
        assert_eq!(h["events"][k]["row"], date);
    }

    let calls = checked("51/grouped_calls");
    let h = &calls[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"11":[2],"14":[2,12]}));
    assert_eq!(h["events"][11]["row"], 10);
    let pair = &h["events"][14];
    assert_eq!(pair["args"], json!([{"From":11},{"From":12}]));
    assert_eq!(pair["requires"][0]["site"]["last"], 11);
    assert_eq!(pair["requires"][1]["site"]["last"], 13);
    assert_eq!(pair["row"], 14);
    assert_eq!(h["events"][15]["row"], 14);
    assert_eq!(h["events"][16]["row"], 15);
    for end in h["shared"]["ends"].as_array().unwrap() {
        assert_eq!(end["after"], 16);
    }
    assert_eq!(h["shared"]["references"]["15"]["lost"], json!({"Move":17}));

    let methods = checked("51/grouped_title");
    assert_eq!(methods[0]["written"]["Ok"]["tail"]["site"]["last"], 9);
    assert_eq!(methods[0]["written"]["Ok"]["terminal"]["last"], 10);
    assert_eq!(methods[0]["values"]["Ok"]["events"][2]["row"], 8);
    assert_eq!(methods[1]["values"]["Ok"]["events"][3]["row"], 16);

    let append = checked("51/grouped_clone");
    let v = &append[0]["values"]["Ok"]["events"];
    assert_eq!(v[6], json!({"op":"Complete","call":7,"row":6}));
    assert_eq!(
        v[8],
        json!({"op":"EndTemporary","dropped":true,"value":4,"row":7,
                "end":include_str!("51/grouped_clone.rs").find(");").unwrap()+2})
    );
}

#[test]
fn a_reborrow_from_a_shared_parameter_can_go_back_to_the_caller() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("shared.rs");
    std::fs::write(&file, "fn whole(r: &String) -> &String { &*r }\n").unwrap();
    let rows = trace_path("checked", "shared", &file);
    assert_eq!(ledger(&rows), [("whole", "Inside")]);
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(h["events"][1]["mode"], "Share");
    assert_eq!(h["events"][2]["input"], json!({"From":1}));
    let p = &rows[0]["proof"]["Ok"]["loans"];
    assert_eq!(p["issues"], json!({}));
    assert_eq!(p["reborrows"].as_object().unwrap().len(), 2);
    let page = output("page", "shared", &file);
    let doc = roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-to") == Some("caller"))
        .collect::<Vec<_>>();
    assert_eq!(arrows.len(), 1);
    assert_eq!(arrows[0].attribute("data-rv-label"), Some("r"));
    assert_eq!(
        arrows[0].attribute("data-tooltip-text"),
        Some("r is copied to the caller.")
    );
}
