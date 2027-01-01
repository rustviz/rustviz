//! Each issue is alone on its own visit. The holder and the
//! operand at the call are reached by both issues in the graph.
use super::*;
use std::collections::BTreeSet;

fn both(r: &Value, owners: [usize; 2], row: u64) {
    ancestors(r, owners, row, 2)
}

fn ancestors(r: &Value, owners: [usize; 2], row: u64, common: usize) {
    assert_eq!(r["decision"], "Inside");
    branches::family(r);
    let mut observed = BTreeSet::new();
    for (i, owner) in owners.into_iter().enumerate() {
        let h = &r["values"]["Ok"][i]["value"];
        let p = &r["proof"]["Ok"][i]["value"]["loans"];
        let refs = h["shared"]["references"].as_object().unwrap();
        assert_eq!(refs.len(), 1);
        let reference = refs.values().next().unwrap();
        assert_eq!(reference["slot"], 3);
        let id = reference["origin"]["Issue"].as_u64().unwrap() as usize;
        let t = &h["turns"][0];
        let start = t["start"].as_u64().unwrap() as usize;
        let last = t["end"].as_u64().unwrap() as usize;
        assert!((start..last).contains(&id));
        assert_eq!(h["events"][id]["op"], "Borrow");
        assert_eq!(h["events"][id]["source"]["slot"], owner);
        assert_eq!(h["shared"]["loans"].as_object().unwrap().len(), 1);
        let [end] = h["shared"]["ends"].as_array().unwrap().as_slice() else {
            panic!("one end")
        };
        assert_eq!(end["issue"], id);
        let pass = end["by"]["Argument"]["operand"].as_u64().unwrap() as usize;
        assert!(pass >= last);
        assert_eq!(h["events"][pass]["source"]["slot"], 3);

        assert_eq!(p["issues"].as_object().unwrap().len(), 1);
        let index = p["issues"][id.to_string()]["index"].as_u64().unwrap();
        assert!(observed.insert(index));
        let ancestors = p["joint"].as_object().unwrap();
        assert_eq!(ancestors.len(), common);
        assert!(ancestors.values().all(|a| a == &json!([0, 1])));
        let operand = p["arguments"][pass.to_string()].as_u64().unwrap();
        assert!(ancestors.contains_key(&operand.to_string()));

        let q = gap(h, row);
        assert_eq!(q[3]["read"], true);
        assert_eq!(q[3]["exclusive"], false);
        let d = &q[owner]["demands"][0];
        assert_eq!(d["issue"], id);
        assert_eq!(d["by"]["Named"]["slot"], 3);
        assert_eq!(q[owner]["exclusive"], false);
        assert_eq!(q[owner]["assign"], false);
        assert_eq!(q[owner]["take"], false);
        for (slot, answer) in q.as_array().unwrap().iter().enumerate() {
            if slot != owner {
                assert!(answer.get("demands").is_none());
            }
        }
    }
    assert_eq!(observed, BTreeSet::from([0, 1]));
}

#[test]
fn different_owners_restrict_both_names_at_a_common_break() {
    let r = &checked("28/either_owner")[0];
    both(r, [1, 2], 10);
    for i in 0..2 {
        let h = &r["values"]["Ok"][i]["value"];
        // Assigning to r before the choice would already count
        // as one installation of a fixed binding.
        assert_eq!(gap(h, 5)[3]["read"], false);
        assert_eq!(gap(h, 5)[3]["assign"], false);
        let local = gap(h, 7 + 2 * i as u64);
        assert_eq!(local[i + 1]["exclusive"], false);
        assert_eq!(local[2 - i]["exclusive"], true);
        assert_eq!(local[3]["read"], true);
        for j in [1, 2] {
            assert_eq!(gap(h, 10)[j]["read"], true);
            assert_eq!(gap(h, 10)[j]["exclusive"], false);
            assert_eq!(gap(h, 11)[j]["exclusive"], true);
            assert_eq!(gap(h, 11)[j]["take"], true);
        }
    }
}

#[test]
fn a_move_on_the_other_arm_wins_over_read_permission() {
    for (file, owners, at) in [("other_owner", [1, 2], 12), ("opposite_arms", [2, 1], 11)] {
        let r = &checked(&format!("28/{file}"))[0];
        both(r, owners, at);
        for i in 0..2 {
            let h = &r["values"]["Ok"][i]["value"];
            for j in [1, 2] {
                assert_eq!(gap(h, at)[j]["read"], false);
                assert_eq!(gap(h, at)[j]["state"]["Full"].is_number(), j == owners[i]);
                assert_eq!(gap(h, at + 1)[j]["read"], false);
            }
            assert_eq!(gap(h, at + 1)[3]["read"], true);
        }
    }
}

#[test]
fn the_two_arms_can_borrow_the_same_name() {
    let rows = checked("28/same_address");
    both(&rows[0], [1, 1], 10);
    both(&rows[1], [2, 2], 15);
    for p in rows[0]["values"]["Ok"].as_array().unwrap() {
        let q = gap(&p["value"], 10);
        assert_eq!(q[1]["exclusive"], false);
        assert_eq!(q[2]["exclusive"], true);
    }
}

#[test]
fn a_reference_result_has_distinct_fresh_inputs_and_one_inspection() {
    let rows = checked("28/picked_address");
    for (r, owners, line) in [(&rows[0], [1, 2], 9), (&rows[1], [2, 1], 14)] {
        both(r, owners, line);
        for v in r["values"]["Ok"].as_array().unwrap() {
            let h = &v["value"];
            let last = h["turns"][0]["end"].as_u64().unwrap() as usize;
            let write = &h["events"][last - 1];
            assert_eq!(write["op"], "Write");
            let arm = v["via"][0]["arm"].as_u64().unwrap() as usize;
            let extent = &h["turns"][0]["fork"]["arms"][arm]["body"];
            let n = |site: &Value, key: &str| site[key].as_u64().unwrap() as usize;
            let from = n(&write["arm_value"], "start");
            let to = n(&write["arm_value"], "end");
            assert!(n(extent, "start") < from && to < n(extent, "end"));
            assert_eq!(
                &include_str!("28/picked_address.rs")[from..to],
                if owners[arm] == 1 { "&a" } else { "&b" }
            );
            assert_eq!(h["events"][last]["op"], "Inspect");
            assert_eq!(h["events"][last]["receipt"], last - 1);
        }
    }
}

#[test]
fn fresh_arms_at_a_pattern_and_an_earlier_supplier() {
    let rows = checked("28/at_match");
    both(&rows[0], [2, 1], 8);
    both(&rows[1], [1, 2], 17);
    // Coercing the whole typed match adds a shared temporary.
    ancestors(&rows[2], [1, 2], 25, 3);
    both(&checked("28/fresh_if_let")[0], [1, 2], 11);
    assert_eq!(
        ledger(&checked("28/fresh_only")),
        [
            ("fresh", "Inside"),
            ("earlier", "Inside"),
            ("later", "Inside"),
            ("show", "Inside")
        ]
    );
}

#[test]
fn one_empty_holder_receives_a_borrow_at_the_common_assignment() {
    let r = &checked("31/first_pointer")[0];
    ancestors(r, [1, 2], 10, 3);
    for i in 0..2 {
        let h = &r["values"]["Ok"][i]["value"];
        let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
        let issue = &h["events"][end - 1];
        let write = &h["events"][end];
        let row = 6 + 2 * i as u64;
        assert_eq!(issue["op"], "Borrow");
        assert_eq!(write["op"], "Write");
        assert_eq!(write["input"], json!({"From":end-1}));
        assert_eq!(write["arm_value"]["first"], row);
        assert_eq!(write["target"]["token"]["first"], 5);
        assert_eq!(write["target"]["slot"], 3);
        assert_eq!(issue["row"], row);
        assert_eq!(write["row"], 9);
        for line in [5, row] {
            let q = gap(h, line);
            assert_eq!(q[3]["state"], "Empty");
            assert_eq!(q[3]["read"], false);
            assert_eq!(q[3]["assign"], false);
        }
        for s in [1, 2] {
            assert_eq!(gap(h, 10)[s]["read"], true);
            assert_eq!(gap(h, 10)[s]["exclusive"], false);
            assert_eq!(gap(h, 11)[s]["exclusive"], true);
        }
    }
}

#[test]
fn parameter_order_does_not_decide_the_issuing_arms() {
    let r = checked("31/one_or_two_writes");
    ancestors(&r[0], [0, 1], 10, 3);
    both(&r[1], [0, 1], 20);
    let r = checked("31/spelling_the_owner");
    both(&r[0], [1, 0], 9);
    ancestors(&r[1], [1, 0], 19, 3);
    ancestors(&checked("31/common_address")[0], [0, 2], 9, 4);
}

#[test]
fn a_move_of_the_other_string_precedes_the_chosen_borrow() {
    for (file, owners, joint) in [
        ("spend_the_other", [1, 0], 3),
        ("twice_the_same", [0, 0], 4),
    ] {
        let r = &checked(&format!("31/{file}"))[0];
        ancestors(r, owners, 12, joint);
        for i in 0..2 {
            let h = &r["values"]["Ok"][i]["value"];
            let q = gap(h, 12);
            let other = if file == "spend_the_other" {
                1 - owners[i]
            } else {
                2
            };
            assert_eq!(q[other]["read"], false);
            assert_eq!(q[other]["assign"], file == "twice_the_same");
            assert_eq!(q[owners[i]]["read"], file == "twice_the_same");
        }
    }
}

#[test]
fn a_previous_borrow_differs_from_a_previous_write() {
    let file = checked("31/previous_address");
    assert_eq!(
        ledger(&file),
        [
            ("again", "Inside"),
            ("here", "Inside"),
            ("earlier", "Inside"),
            ("show", "Inside")
        ]
    );
    branches::family(&file[0]);
    for (arm, path) in file[0]["values"]["Ok"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let h = &path["value"];
        let refs = h["shared"]["references"].as_object().unwrap();
        assert_eq!(refs.len(), 2);
        assert_eq!(h["shared"]["ends"].as_array().unwrap().len(), 2);
        let before = gap(h, 5);
        let after = gap(h, 6);
        let old = before[3]["state"]["Full"].as_u64().unwrap();
        let latest = after[3]["state"]["Full"].as_u64().unwrap();
        assert!(old < latest);
        let issue = refs[&latest.to_string()]["origin"]["Issue"]
            .as_u64()
            .unwrap() as usize;
        assert_eq!(h["events"][issue]["source"]["slot"], 1 + arm);
        assert_eq!(
            after[1 + arm]["demands"][0]["by"]["Named"]["receipt"],
            latest
        );
        assert!(after[2 - arm].get("demands").is_none());
        assert!(gap(h, 7)[1 + arm].get("demands").is_none());
    }
    ancestors(&file[1], [1, 2], 12, 3);
}
