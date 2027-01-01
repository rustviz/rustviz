//! A lifetime bound has a direction. Check both the original program
//! and edits compiled in its original scope.
use super::*;

fn example(name: &str) -> Vec<Value> {
    let rows = checked(name);
    assert!(
        rows.iter().all(|row| row["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    rows
}

#[test]
fn the_same_bound_can_keep_one_argument_or_both() {
    let rows = example("31/direction");
    let src = include_str!("31/direction.rs");
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"5":[2,3],"15":[12]}));
    let calls = &rows[2]["proof"]["Ok"]["loans"]["instances"];
    for (i, output) in [(0, 1), (1, 0)] {
        let c = &calls[i];
        assert_eq!(c["outlives"], json!([c["early"]]));
        assert_eq!(c["result"], c["early"][output]);
    }
    assert_eq!(h["shared"]["ends"][2]["issue"], 13);
    assert_eq!(h["shared"]["ends"][2]["after"], 14);
    assert_eq!(ops(h)[14], ("Complete", 11));
    check_edit(src, h, 8, 0, "assign", "x = 0;", &[("E0506", 8, 7)]);
    check_edit(src, h, 8, 1, "assign", "y = 0;", &[("E0506", 8, 7)]);
    check_edit(src, h, 9, 1, "assign", "y = 0;", &[]);
    check_edit(src, h, 10, 2, "read", "p;", &[("E0506", 9, 7)]);
    check_edit(src, h, 12, 1, "assign", "y = 0;", &[]);
    check_edit(src, h, 12, 0, "assign", "x = 0;", &[("E0506", 12, 11)]);
    check_edit(src, h, 13, 4, "read", "q;", &[]);
}

#[test]
fn a_middle_region_without_an_operand_still_transmits_demand() {
    let rows = example("31/through");
    let src = include_str!("31/through.rs");
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(
        rows[0]["proof"]["Ok"]["loans"]["assumptions"],
        json!([[1, 2], [2, 3]])
    );
    let calls = &rows[2]["proof"]["Ok"]["loans"]["instances"];
    for i in [0, 1] {
        let r = &calls[i]["early"];
        assert_eq!(calls[i]["outlives"], json!([[r[0], r[1]], [r[1], r[2]]]));
    }
    let items = |i: usize| calls[i]["early"].as_array().unwrap();
    assert!(items(0).iter().all(|v| !items(1).contains(v)));
    assert_eq!(h["shared"]["results"]["18"], json!([3, 4, 9, 10]));
    assert_eq!(gap(h, 17)[1]["demands"].as_array().unwrap().len(), 2);
    check_edit(
        src,
        h,
        17,
        0,
        "exclusive",
        "let probe = &mut x;",
        &[("E0502", 17, 14)],
    );
    check_edit(
        src,
        h,
        17,
        2,
        "exclusive",
        "let probe = &mut z;",
        &[("E0502", 17, 15)],
    );
    check_edit(src, h, 18, 0, "exclusive", "let probe = &mut x;", &[]);
    check_edit(src, h, 19, 4, "read", "b;", &[]);
    check_edit(src, h, 19, 5, "read", "q;", &[("E0506", 18, 14)]);
}

#[test]
fn an_independent_result_is_still_supplied_and_can_be_forwarded() {
    let rows = example("31/permanent");
    let h = &rows[3]["values"]["Ok"];
    let evidence = &rows[3]["proof"]["Ok"]["loans"];
    assert_eq!(
        h["shared"]["results"],
        json!({"3":[],"10":[],"13":[],"15":[]})
    );
    assert_eq!(h["shared"]["ends"][0]["after"], 2);
    assert_eq!(ops(h)[2], ("Complete", 8));
    assert_eq!(evidence["instances"][0]["result"], 0);
    let fresh = &evidence["instances"][2];
    assert_eq!(fresh["early"], json!([fresh["result"]]));
    assert_ne!(fresh["result"], 0);
    assert_eq!(h["events"][15]["args"], json!([{"From":13}]));
    check_edit(include_str!("31/permanent.rs"), h, 10, 1, "read", "a;", &[]);
}

#[test]
fn an_input_promising_static_is_already_required_on_discard() {
    let rows = example("31/promises");
    let bound = &rows[0]["proof"]["Ok"]["loans"];
    assert_eq!(bound["assumptions"], json!([[1, 0]]));
    let both = &rows[2]["proof"]["Ok"]["loans"];
    assert_eq!(both["assumptions"], json!([[1, 2], [2, 1]]));
    let relay = &rows[3]["proof"]["Ok"]["loans"];
    assert_eq!(relay["assumptions"], json!([[1, 2]]));
    let printed = &rows[4];
    let always = &printed["proof"]["Ok"]["loans"]["instances"][0];
    assert_eq!(always["outlives"], json!([[always["early"][0], 0]]));
    assert!(printed["values"]["Ok"]["events"][1]
        .get("requires")
        .is_none());
}

#[test]
fn only_lifetime_predicates_and_inferred_call_arguments_qualify() {
    let ledger_rows = membership(
        "bound_limits",
        r#"
#![allow(unused)]
fn closed<'a: 'a>(x: &'a str) -> &'a str {x}
fn explicit() { let r=closed::<'static>("s"); }
fn generic<'a,T>(x: &'a T) -> &'a T {x}
fn types<'a>(x: &'a str) -> &'a str where str: 'a {x}
fn invoke() { let r=types("s"); }
"#,
    );
    assert_eq!(
        ledger(&ledger_rows),
        [
            ("closed", "Inside"),
            ("explicit", "Outside"),
            ("generic", "Outside"),
            ("types", "Outside"),
            ("invoke", "Outside")
        ]
    );
}

#[test]
fn redundant_and_recursive_bounds_are_checked_at_their_calls() {
    let src = r#"
#![allow(unused)]
fn same<'a: 'a>(x: &'a str) -> &'a str where 'static: 'a {x}
fn both<'a: 'static + 'b, 'b>(x: &'a str, y: &'b str) -> &'b str {x}
fn call(){
    let r = same("hello");
    let q = both("hello",r);
    let s = q;
}
"#;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("redundant.rs");
    std::fs::write(&file, src).unwrap();
    let records = trace_path("checked", "redundant", &file);
    for r in &records {
        assert!(
            r["proof"]["Ok"].is_object(),
            "{} {:?} {:?}",
            r["name"],
            r["decision"],
            r["proof"]
        );
    }
    let selected: Vec<_> = records[2]["values"]["Ok"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "Call")
        .map(|e| {
            e["requires"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["position"].as_u64().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(selected, [vec![0], vec![1]]);
}

#[test]
fn discarding_the_result_does_not_cancel_a_static_promise() {
    let source =
        "fn save<'a: 'static>(p: &'a i32) -> &'a i32 { p }\nfn call() {\n    let x = 1;\n}\n";
    check_insertion(source, 4, "save(&x);", false, &[("E0597", 4, 4)]);
}
