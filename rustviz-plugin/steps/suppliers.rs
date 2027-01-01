//! The incoming lookup, the reaching address and the active loan
//! are separate questions. Check their relation on each visit.
use super::*;

fn history_at(row: &Value, i: usize) -> &Value {
    &row["values"]["Ok"][i]["value"]
}

#[test]
fn a_copy_can_keep_the_original_borrow_alive() {
    let rows = checked("27/read_again");
    for (i, r) in rows[..2].iter().enumerate() {
        branches::family(r);
        let later = if i == 0 { 9 } else { 18 };
        for leg in 0..2 {
            let h = history_at(r, leg);
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends.len(), 2 - i);
            let held = &gap(h, later)[1];
            assert_eq!(held["exclusive"], false);
            let d = held["demands"].as_array().unwrap();
            assert_eq!(d.len(), 1);
            assert_eq!(d[0]["by"]["Named"]["slot"], 3);
            let last = &ends[1 - i];
            assert_eq!(last["issue"], d[0]["issue"]);
            let call = last["after"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][call]["row"], later);
            assert_eq!(gap(h, later + 1)[1]["exclusive"], true);
            if i == 0 {
                let end = &ends[0];
                assert_eq!(end["turn"] == 0, leg == 1);
                assert_eq!(end["by"]["Argument"].is_object(), leg == 0);
            }
        }
    }
}

#[test]
fn two_holders_need_one_or_two_ends() {
    let rows = checked("27/pair_of_names");
    for (i, r) in rows[..2].iter().enumerate() {
        branches::family(r);
        for leg in 0..2 {
            let h = history_at(r, leg);
            let row = 6 + i as u64 * 9;
            let demands = gap(h, row)[1]["demands"].as_array().unwrap();
            assert_eq!(demands.len(), 2);
            assert_eq!(demands[0]["issue"] == demands[1]["issue"], i == 0);
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends.len(), i + 2); // including push_str
            let mut users = vec![];
            for end in &ends[..=i] {
                if leg == 0 {
                    assert!(end["by"]["Argument"].is_object());
                } else {
                    assert_eq!(end["turn"], 0);
                    for d in end["departed"].as_array().unwrap() {
                        users.push(d["slot"].as_u64().unwrap());
                        assert_eq!(d["uses"][0]["first"], row + 1);
                    }
                }
            }
            if leg == 1 {
                assert_eq!(users, [2, 3]);
            }
            assert_eq!(gap(h, row + 3)[1]["exclusive"], true);
        }
    }
}

#[test]
fn another_dispatch_can_be_the_last_demand() {
    let rows = checked("27/two_tests");
    for r in &rows[..2] {
        branches::family(r);
    }
    for k in 0..4 {
        let a = history_at(&rows[0], k);
        assert_eq!(a["turns"].as_array().unwrap().len(), 2);
        assert_eq!(gap(a, 8)[2]["exclusive"], false);
        assert_eq!(gap(a, 11)[2]["exclusive"], true);
        let e = &a["shared"]["ends"][0];
        if k % 2 == 1 {
            assert_eq!(e["turn"], 1);
            assert_eq!(e["departed"][0]["uses"][0]["first"], 9);
        } else {
            assert_eq!(a["events"][e["after"].as_u64().unwrap() as usize]["row"], 9);
        }

        let h = history_at(&rows[1], k);
        let middle = gap(h, 19);
        assert_eq!(middle[2]["exclusive"], true);
        assert_eq!(middle[2]["take"], false);
        assert_eq!(middle[3]["read"], false);
        assert_eq!(middle[3]["invalid"]["Activation"].is_number(), k < 2);
        assert_eq!(gap(h, 22)[2]["read"], false);
        let why = &gap(h, 22)[3]["invalid"];
        assert_eq!(why["Activation"].is_number(), k < 2);
        assert_eq!(why["Move"].is_number(), k == 2);
    }
}

#[test]
fn a_reborrow_through_a_parameter_waits_on_its_leg() {
    let rows = checked("27/reborrow");
    let a = &rows[0];
    branches::family(a);
    let h = history_at(a, 0);
    for i in [6, 7] {
        let pointer = &gap(h, i)[1];
        assert_eq!(pointer["read"], true);
        assert_eq!(pointer["exclusive"], false);
        assert_eq!(pointer["take"], false);
        assert_eq!(pointer["through"]["read"], true);
        assert_eq!(pointer["through"]["write"], false);
    }
    for k in [0, 1] {
        let path = history_at(a, k);
        let p = &a["proof"]["Ok"][k]["value"]["loans"];
        assert_eq!(p["activations"].as_object().unwrap().len(), 2 - k);
        assert_eq!(p["ends"].as_array().unwrap().len(), 2 - k);
        assert_eq!(gap(path, 10)[1]["through"]["write"], true);
        assert_eq!(gap(path, 11)[1]["take"], true);
    }
}

#[test]
fn a_refill_restores_the_owner_but_cannot_repair_the_old_reference() {
    let rows = checked("27/same_owner");
    for (i, (at, kind)) in [(8, "Move"), (15, "Replace"), (22, "Borrow")]
        .into_iter()
        .enumerate()
    {
        let r = &rows[i];
        branches::family(r);
        for k in [0, 1] {
            let h = history_at(r, k);
            let q = gap(h, at);
            assert_eq!(q[1]["exclusive"], true);
            let alias = q.as_array().unwrap().last().unwrap();
            assert_eq!(alias["read"], false);
            assert_eq!(alias["invalid"][kind].is_number(), k == 0);
        }
    }
}

#[test]
fn a_literal_test_keeps_both_sides_but_a_wildcard_alone_reads_nothing() {
    let rows = checked("27/still_checked");
    for (r, count, owner, before, after) in [(&rows[0], 2, 0, 5, 8), (&rows[1], 3, 1, 13, 18)] {
        branches::family(r);
        let paths = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), count);
        for (i, visit) in paths.iter().enumerate() {
            let h = &visit["value"];
            assert_eq!(gap(h, before)[owner]["exclusive"], false);
            assert_eq!(gap(h, after)[owner]["exclusive"], true);
            let end = &h["shared"]["ends"][0];
            if i == 0 {
                assert!(end["by"]["Argument"].is_object());
            } else {
                assert_eq!(end["turn"], count - 1 - i);
                assert_eq!(end["departed"][0]["uses"].as_array().unwrap().len(), 1);
            }
        }
    }
    assert_eq!(rows[2]["decision"], "Inside");
    let subject = &rows[2]["values"]["Ok"];
    assert_eq!(subject["events"][1]["op"], "Mention");
    assert!(subject["turns"].is_null());
    assert_eq!(gap(subject, 23)[0]["read"], false);
    assert_eq!(rows[3]["decision"], "Inside");
}

#[test]
fn one_public_entrance_keeps_two_distinct_analysis_edges() {
    let rows = checked("27/middle_way");
    let r = &rows[0];
    branches::family(r);
    let h = history_at(r, 1);
    let ends = &h["shared"]["ends"];
    let raw = &r["proof"]["Ok"][1]["value"]["loans"]["ends"];
    for (index, holder) in [(0, 2), (1, 3)] {
        assert_eq!(ends[index]["turn"], 0);
        assert_eq!(ends[index]["departed"][0]["slot"], holder);
        assert_eq!(ends[index]["issue"], raw[1 - index]["issue"]);
    }
    assert_eq!(raw[0]["before"], raw[1]["after"]);
    assert_ne!(raw[0]["after"][0], raw[0]["before"][0]);
    assert_ne!(raw[1]["after"][0], raw[1]["before"][0]);
    assert_eq!(gap(h, 9)[1]["exclusive"], true);
}

#[test]
fn an_initializer_can_contain_a_whole_lifetime_of_the_same_spelling() {
    let examples = checked("29/after_the_block");
    assert_eq!(
        ledger(&examples),
        [
            ("two_names", "Inside"),
            ("different_blocks", "Inside"),
            ("at_once", "Inside")
        ]
    );
    let here = &examples[2]["values"]["Ok"][0]["value"];
    assert_eq!(gap(here, 26)[1]["hidden_by"], 2);
    assert_eq!(gap(here, 26)[1]["read"], false);
    let paths = examples[0]["values"]["Ok"].as_array().unwrap();
    for path in paths {
        let h = &path["value"];
        let events = h["events"].as_array().unwrap();
        let put = events
            .iter()
            .position(|e| e["target"]["slot"] == 1)
            .unwrap();
        assert!(put >= h["turns"][0]["end"].as_u64().unwrap() as usize);
        assert_eq!(events[put]["row"], 8);
    }
}

#[test]
fn two_first_obstacles_can_have_one_visible_date() {
    let rows = checked("29/one_verb");
    for (i, r) in rows[..2].iter().enumerate() {
        let at = if i == 0 { 5 } else { 14 };
        for (arm, path) in r["values"]["Ok"].as_array().unwrap().iter().enumerate() {
            let last = gap(&path["value"], at);
            let kind = if arm == i { "Borrow" } else { "Activation" };
            assert_eq!(last[2]["read"], false);
            assert!(last[2]["invalid"][kind].is_number());
        }
    }
}

#[test]
fn distinguish_a_delayed_reference_from_two_suppliers_and_a_choice_in_a_call() {
    let source = r#"#![allow(unused)]
fn show(r:&String){}
fn both(s:&String, n:i32){}
fn once(c:bool,x:String) { let r; if c {r=&x;} }
fn two(c:bool,x:String) { let r; r=if c {&x} else {&x}; }
fn block(c:bool,x:String) { let r={ if c {&x} else {&x} }; }
fn inside(c:bool,x:String) { show({ if c {&x} else {&x} }); }
fn nested(n:u8,x:String) { both(&x, 4 + match n { 0 => 1, _ => 2 }); }
fn parameter(mut r:&str) { r="new"; }
"#;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("suppliers.rs");
    std::fs::write(&file, source).unwrap();
    let page = output("page", "suppliers", &file);
    let notices = page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["notice"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        json!(notices),
        json!([
            null,
            null,
            "MissingElse",
            "ChosenUse",
            "ReferenceBlock",
            "IfArgument",
            "MatchArgument",
            "SecondReference"
        ])
    );
}
