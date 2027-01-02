//! A call can borrow on one arm without lending to its siblings.
use super::*;

#[test]
fn the_later_inputs_know_the_kind_of_the_waiting_input() {
    let rows = checked("25/wait_in_arm");
    let paths = rows[3]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for (i, p) in paths.iter().enumerate() {
        let h = &p["value"];
        let read = i == 0;
        for line in [9, 10] {
            let a = &gap(h, line + i as u64 * 5)[1];
            assert_eq!(a["read"], read);
            assert_eq!(a["exclusive"], false);
            assert_eq!(a["assign"], false);
            assert_eq!(a["take"], false);
            let demands = a["demands"].as_array().unwrap();
            assert_eq!(demands.len(), 1);
            let issue = demands[0]["issue"].as_u64().unwrap() as usize;
            let holder = &demands[0]["by"]["Argument"];
            assert_eq!(holder["operand"], issue);
            assert_eq!(h["events"][issue]["op"], "Borrow");
            assert_eq!(h["events"][issue]["source"]["slot"], 1);
            assert_eq!(h["shared"]["ends"][0]["by"]["Argument"], *holder);
        }
        // First break on the return edge, then the break after the join.
        for row in [12 + 5 * i as u64, 18] {
            let a = &gap(h, row)[1];
            assert_eq!(a["read"], true);
            assert_eq!(a["exclusive"], true);
            assert_eq!(a["assign"], true);
            assert_eq!(a["take"], false);
        }
    }
}

#[test]
fn a_reservation_and_its_activation_have_the_same_visits() {
    let rows = checked("25/reserved_in_arm");
    for (r, counts) in rows.iter().zip([&[2, 1][..], &[1, 2, 0][..]]) {
        let proofs = r["proof"]["Ok"].as_array().unwrap();
        assert_eq!(proofs.len(), counts.len());
        let mut all = std::collections::BTreeSet::new();
        for (visit, &count) in proofs.iter().zip(counts) {
            let loans = &visit["value"]["loans"];
            if count == 0 {
                assert!(loans.is_null());
                continue;
            }
            let issues = loans["issues"].as_object().unwrap();
            let activations = loans["activations"].as_object().unwrap();
            assert_eq!(issues.len(), count);
            assert_eq!(activations.len(), 1);
            assert_eq!(loans["ends"].as_array().unwrap().len(), count);
            let mut reserved = 0;
            for w in issues.values() {
                let k = w["index"].as_u64().unwrap();
                assert!(all.insert(k));
                if let Some(at) = activations.get(&k.to_string()) {
                    assert_ne!(*at, w["reserve"]);
                    reserved += 1;
                }
            }
            assert_eq!(reserved, 1);
        }
        assert_eq!(all.len(), 3);
    }
}

#[test]
fn a_borrow_before_the_switch_ends_before_both_arms() {
    let rows = checked("25/call_before_choice");
    for r in &rows[3..] {
        let visits = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(visits.len(), 2);
        for v in visits {
            let h = &v["value"];
            let start = h["turns"][0]["start"].as_u64().unwrap();
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert!(ends[0]["after"].as_u64().unwrap() < start);
            for e in &ends[1..] {
                assert!(e["issue"].as_u64().unwrap() >= start);
            }
        }
    }
    let examples = checked("25/short_cases");
    assert_eq!(
        ledger(&examples),
        [
            ("show", "Inside"),
            ("take", "Inside"),
            ("plain", "Inside"),
            ("holder", "Inside"),
            ("carried", "Inside"),
            ("after", "Inside")
        ]
    );
}

#[test]
fn a_method_can_return_before_its_unit_value_leaves_the_block() {
    let rows = checked("25/unit_methods");
    assert_eq!(
        ledger(&rows),
        [
            ("done", "Inside"),
            ("nested", "Inside"),
            ("write", "Inside"),
            ("unpack", "Inside"),
            ("argument", "Inside"),
        ]
    );
    let unpack = &rows[3]["values"]["Ok"];
    assert_eq!(
        unpack[0]["value"]["events"][2]["field"]["path"],
        json!([1, 0])
    );
    assert_eq!(unpack[0]["value"]["events"][4]["cause"]["Exit"], 1);
    assert_eq!(unpack[1]["value"]["events"].as_array().unwrap().len(), 2);
    for (f, row, owner) in [(1, 6u64, 0), (2, 12, 1), (4, 26, 1)] {
        let paths = &rows[f]["values"]["Ok"];
        let h = if f == 1 { paths } else { &paths[0]["value"] };
        let events = h["events"].as_array().unwrap();
        let complete = events.iter().find(|e| e["op"] == "Complete").unwrap();
        assert_eq!(complete["row"], row);
        let output = &events[complete["call"].as_u64().unwrap() as usize];
        assert_eq!(output["op"], "Call");
        assert_eq!(output["row"], row + 1);
        assert_eq!(gap(h, row + 1)[owner]["exclusive"], true);
    }
}
