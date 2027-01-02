//! A tag test can leave an entire result or just some of its fields.
use super::*;

#[test]
fn a_tag_test_has_one_drop_per_visit_at_the_right_side_of_the_join() {
    for (name, matched, at) in [("two_endings", false, 8), ("one_ending", true, 11)] {
        let rows = checked(&format!("32/{name}"));
        let visits = rows[2]["values"]["Ok"].as_array().unwrap();
        assert_eq!(visits.len(), 2);
        let mut blocks = std::collections::BTreeSet::new();
        for (arm, path) in visits.iter().enumerate() {
            let h = &path["value"];
            let t = &h["turns"][0];
            let es = h["events"].as_array().unwrap();
            let call = t["input"]["From"].as_u64().unwrap() as usize;
            assert_eq!(es[call]["op"], "Call");
            assert_eq!(es[call]["row"], 6);
            assert_eq!(t["start"], call + 1);
            let end = t["end"].as_u64().unwrap() as usize;
            let at_drop = if matched {
                end
            } else if arm == 0 {
                end - 1
            } else {
                call + 1
            };
            let e = &es[at_drop];
            assert_eq!(e["op"], "Drop");
            assert_eq!(e["value"], call);
            assert_eq!(e["cause"]["Test"]["turn"], 0);
            assert_eq!(e["row"], at);
            assert_eq!(e["cause"]["Test"]["completed"]["last"], at);
            if arm == 0 {
                assert_eq!(es[at_drop - 1]["cause"], json!({"Exit":2}));
                assert_eq!(h["closes"][0]["cut"], at_drop);
            } else if matched {
                // A unit call in the tail supplies the return place
                // before the joined destruction of the subject.
                assert_eq!(es[at_drop - 2]["op"], "Call");
                assert_eq!(es[at_drop - 2]["result"], "Unit");
                assert_eq!(es[at_drop - 1]["op"], "Return");
                assert_eq!(es[at_drop - 1]["input"]["From"], at_drop - 2);
            } else {
                assert_eq!(es[at_drop + 1]["op"], "Read");
            }
            let drops = rows[2]["proof"]["Ok"][arm]["value"]["drops"]
                .as_array()
                .unwrap();
            blocks.insert(drops[usize::from(arm == 0)].as_u64().unwrap());
        }
        assert_eq!(blocks.len(), if matched { 1 } else { 2 });
    }
}

#[test]
fn each_ordinary_end_pays_for_its_own_call() {
    let rows = checked("32/two_temporaries");
    let visits = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 3);
    for (i, v) in visits.iter().enumerate() {
        let h = &v["value"];
        let ends = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| !e["cause"]["Test"].is_null())
            .map(|e| {
                let k = e["cause"]["Test"]["turn"].as_u64().unwrap() as usize;
                assert_eq!(h["turns"][k]["input"]["From"], e["value"]);
                (k, e["row"].as_u64().unwrap())
            })
            .collect::<Vec<_>>();
        if i < 2 {
            assert_eq!(ends, [(1, 9), (0, 11)])
        } else {
            assert_eq!(ends, [(0, 11)])
        }
    }
    let rows = checked("32/earlier_in_a_tail");
    let h = &rows[2]["values"]["Ok"][0]["value"];
    let ends = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "Drop")
        .map(|e| e["row"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ends, [9, 11, 12]);
}

#[test]
fn the_first_break_is_beyond_the_temporary() {
    for (example, after) in [("first_test", 9), ("grouped_match", 11)] {
        let rows = checked(&format!("32/{example}"));
        for v in rows.last().unwrap()["values"]["Ok"].as_array().unwrap() {
            let h = &v["value"];
            let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][end]["row"], after);
            let cut = h["gaps"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| g["cut"] == end + 1)
                .unwrap();
            assert_eq!(cut["first"], after + 1);
        }
    }
}

#[test]
fn named_test_and_binding_pattern_remain_different() {
    let rows = checked("32/which_value");
    let h = &rows[1]["values"]["Ok"][0]["value"];
    let k = h["turns"][0]["input"]["From"].as_u64().unwrap() as usize;
    assert_eq!(h["events"][k]["mode"], "Discriminant");
    assert!(h["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["cause"]["Test"].is_null()));
    let rows = checked("32/binding_in_the_arm");
    for i in [2, 4] {
        // Opening the result needs its own receipt. Testing
        // the tag leaves the field for the successful pattern.
        assert_eq!(rows[i]["decision"], "Inside");
        let paths = rows[i]["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), 2);
        for (arm, path) in paths.iter().enumerate() {
            let h = &path["value"];
            let e = h["events"].as_array().unwrap();
            let k = h["turns"][0]["input"]["From"].as_u64().unwrap() as usize;
            assert_eq!(e[k - 2]["op"], "Call");
            assert_eq!(e[k - 1]["op"], "Write");
            assert_eq!(e[k]["mode"], "Discriminant");
            assert_eq!(e[k]["receipt"], k - 1);
            if arm == 0 {
                assert_eq!(e[k + 1]["mode"], "Move");
                assert_eq!(e[k + 1]["receipt"], k - 1);
                assert_eq!(e[k + 2]["op"], "Write");
            }
            assert!(!e.iter().any(|ev| ev["op"] == "Drop"));
        }
        assert_eq!(rows[i + 1]["decision"], "Inside");
    }
}

#[test]
fn a_tag_test_without_drop_glue_only_uses_the_result() {
    let rows = checked("32/just_the_variant");
    for (r, row) in rows[2..].iter().zip([7, 14]) {
        let visits = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(visits.len(), 2);
        for path in visits {
            let h = &path["value"];
            assert_eq!(h["turns"][0]["input"]["From"], 0);
            assert_eq!(h["events"][0]["op"], "Call");
            assert_eq!(h["events"][0]["row"], row);
            assert_eq!(h["events"].as_array().unwrap().len(), 1);
        }
    }
}

#[test]
fn each_arm_accounts_for_exactly_the_fields_left_at_the_close() {
    let rows = checked("139/from_calls");
    let paths = |name: &str| {
        let r = rows.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(r["decision"], "Inside");
        r["values"]["Ok"].as_array().unwrap()
    };
    let ends = |name: &str| {
        paths(name)
            .iter()
            .map(|v| {
                v["value"]["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["op"] == "Drop")
                    .map(|e| {
                        (
                            e["row"].as_u64().unwrap(),
                            e["cause"]["Exit"].as_u64().unwrap(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(ends("by_reference"), [vec![(20, 0)], vec![(20, 0)]]);
    assert_eq!(ends("by_value"), [vec![], vec![]]);
    assert_eq!(ends("address"), [vec![(42, 1)], vec![]]);
    // The two results belong to one enclosing statement.
    // Their stack is unwound after the call, second before first.
    assert_eq!(
        ends("together"),
        [vec![(80, 2), (80, 0)], vec![(80, 0)], vec![(80, 2)], vec![]]
    );
    let p = &paths("address")[0]["value"];
    let e = &p["events"];
    assert_eq!(e[2]["mode"], "Discriminant");
    assert_eq!(e[2]["receipt"], 1);
    assert_eq!(e[3]["field"]["path"], json!([0, 0]));
    assert_eq!(e[3]["receipt"], 1);
    assert_eq!(e[6]["target"]["slot"], 0);
    assert_eq!(p["turns"][0]["end"], 7);
    assert_eq!(e[7]["value"], 1);
    assert_eq!(e[8]["receipt"], 6);
}

#[test]
fn reserve_the_if_let_name_before_reading_the_arguments() {
    let rows = checked("139/from_constructors");
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let decls = row("inside")["written"]["Ok"]["bindings"]
        .as_array()
        .unwrap();
    let order = decls
        .iter()
        .map(|b| {
            (
                b["name"].as_str().unwrap(),
                b["token"]["first"].as_u64().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(order, [("text", 62), ("()", 66), ("s", 63), ("x", 64)]);
    let err = &row("promoted")["written"]["Err"];
    assert_eq!(err["reason"], "PatternBinding");
    assert_eq!(err["site"]["first"], 83);
    assert_eq!(row("literal")["decision"], "Inside");
}
