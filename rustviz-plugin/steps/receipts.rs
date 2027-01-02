//! Installing an address and keeping its lifetime are independent.
//! These rows are the lines *before* which we try a statement.
use super::*;

fn full(h: &Value, at: u64, slot: usize) -> u64 {
    gap(h, at)[slot]["state"]["Full"].as_u64().unwrap()
}

#[test]
fn the_latest_receipt_and_the_same_incoming_value_on_the_skip() {
    let rows = checked("68/longer");
    let choose = &rows[0];
    branches::family(choose);
    for (arm, path) in choose["values"]["Ok"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let h = &path["value"];
        let old = full(h, 3, 2);
        let new = full(h, 6, 2);
        assert_eq!(old == new, arm == 1);
        let refs = &h["shared"]["references"];
        let id = refs[new.to_string()]["origin"]["Issue"].as_u64().unwrap() as usize;
        assert_eq!(h["events"][id]["source"]["slot"], 1 - arm);
        assert_eq!(
            gap(h, 6)[1 - arm]["demands"][0]["by"]["Named"]["receipt"],
            new
        );
        for slot in [0, 1] {
            assert_eq!(gap(h, 6)[slot]["take"], false);
            assert_eq!(gap(h, 7)[slot]["take"], true);
        }
        if arm == 0 {
            let entry = h["shared"]["ends"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["turn"] == 0)
                .unwrap();
            assert_eq!(entry["departed"][0]["receipt"], old);
            assert_eq!(entry["departed"][0]["uses"][0]["first"], 6);
            assert_eq!(gap(h, 4)[0]["take"], true);
        }
    }
}

#[test]
fn the_new_pointer_can_work_while_the_old_and_new_objects_are_both_frozen() {
    let rows = checked("68/changed_base");
    let h = &rows[0]["values"]["Ok"];
    let old = full(h, 4, 2);
    let new = full(h, 5, 2);
    assert!(old < new);
    assert_eq!(gap(h, 4)[2]["read"], false);
    assert_eq!(gap(h, 4)[2]["assign"], true);
    for at in [5, 6] {
        let got = gap(h, at);
        assert_eq!(got[2]["through"]["write"], true);
        assert_eq!(got[0]["read"], false);
        assert_eq!(got[1]["read"], false);
    }
    for slot in [0, 1] {
        assert_eq!(gap(h, 7)[slot]["read"], true);
    }
    let first = &h["shared"]["ends"][0];
    assert_eq!(first["after"], new);
    let last = first["by"]["Replaced"]["last"].as_u64().unwrap();
    assert!(last > new);
    assert_eq!(h["events"][last as usize]["row"], 5);
    assert_eq!(h["shared"]["ends"][1]["by"]["Lifetime"]["receipt"], new);
    assert_eq!(h["shared"]["ends"][2]["by"]["Named"]["receipt"], new);
    let flows = rows[0]["proof"]["Ok"]["loans"]["flows"]
        .as_object()
        .unwrap();
    let pair = flows
        .values()
        .find(|paths| paths.as_array().unwrap().len() == 2)
        .unwrap();
    assert_ne!(pair[0], pair[1]);
    assert_eq!(
        pair[0].as_array().unwrap().last(),
        pair[1].as_array().unwrap().last()
    );
    for r in &rows[1..] {
        branches::family(r);
    }
    for path in rows[1]["values"]["Ok"].as_array().unwrap() {
        let h = &path["value"];
        assert_eq!(gap(h, 15)[3]["read"], false);
        assert_eq!(gap(h, 16)[3]["read"], true);
    }
}

#[test]
fn an_extra_read_extends_both_definitions_on_just_one_of_three_visits() {
    let rows = checked("68/two_intervals");
    branches::family(&rows[1]);
    let histories = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(histories.len(), 3);
    for (i, path) in histories.iter().enumerate() {
        let h = &path["value"];
        let a = &gap(h, 16)[5];
        assert_eq!(full(h, 16, 5) != full(h, 5, 5), i == 1);
        assert!(a["invalid"].is_null() && a["demands"].is_null());
        assert_eq!(a["read"], false);
        assert_eq!(a["assign"], true);
        assert_eq!(a["interference"]["visit"], 1);
        assert_eq!(a["interference"]["from"], 4);
        assert_eq!(a["interference"]["conflict"][1], 13);
    }
    let single = &gap(&rows[2]["values"]["Ok"], 25)[2];
    assert_eq!(single["read"], false);
    assert!(single["invalid"].is_null());
    assert_eq!(single["interference"]["visit"], 0);
    assert_eq!(single["interference"]["from"], 20);
    assert_eq!(single["interference"]["conflict"][1], 24);
}

#[test]
fn a_lifetime_can_reach_an_input_via_a_different_arm() {
    let rows = checked("68/caller_lifetime");
    let a = &rows[0]["values"]["Ok"];
    let b = &rows[1]["values"]["Ok"];
    assert_eq!(a["shared"]["caller_bound"], json!([0, 2]));
    assert_eq!(b["shared"]["caller_bound"], json!([0]));
    assert_eq!(gap(a, 4)[2]["assign"], true);
    assert_eq!(gap(b, 12)[2]["assign"], true);
    for path in rows[2]["values"]["Ok"].as_array().unwrap() {
        assert_eq!(path["value"]["shared"]["caller_bound"], json!([1, 3]));
    }
    let other = &rows[3]["values"]["Ok"];
    let then = &other[0]["value"]["shared"]["ends"][0];
    let skip = &other[1]["value"]["shared"]["ends"][0];
    assert_eq!(then["issue"], skip["issue"]);
    assert_eq!(then["by"]["Replaced"]["slot"], 1);
    assert_eq!(skip["by"]["Parameter"]["slot"], 1);
    let same = &rows[4]["values"]["Ok"];
    let installed = full(same, 37, 0);
    assert_eq!(same["shared"]["ends"][0]["after"], installed);
    assert_eq!(gap(same, 37)[0]["through"]["write"], true);
}

#[test]
fn the_borrow_that_expires_one_receipt_can_also_supply_the_next() {
    let rows = checked("68/repeated_borrow");
    let h = &rows[0]["values"]["Ok"];
    let (old, new) = (full(h, 3, 1), full(h, 4, 1));
    let refs = &h["shared"]["references"];
    let issue = &refs[new.to_string()]["origin"]["Issue"];
    assert!(issue.is_number());
    assert_eq!(&refs[old.to_string()]["lost"]["Borrow"], issue);
    assert!(refs[new.to_string()]["lost"].is_null());
    assert_eq!(gap(h, 4)[1]["read"], true);
    let rows = checked("68/renewed");
    let h = &rows[0]["values"]["Ok"];
    for (row, base) in [(3, 0), (5, 1), (7, 2)] {
        let old = full(h, row, 3);
        let hit = gap(h, row + 1)[3]["invalid"]["Replace"].as_u64().unwrap();
        assert_eq!(h["events"][hit as usize]["target"]["slot"], base);
        assert_eq!(
            h["shared"]["references"][old.to_string()]["lost"]["Replace"],
            hit
        );
        assert_eq!(gap(h, row + 1)[3]["read"], false);
        assert_eq!(gap(h, row + 2)[3]["read"], true);
    }
}
