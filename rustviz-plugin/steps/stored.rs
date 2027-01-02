//! What changes between a result delivered to a binding and a result
//! delivered to a place by assignment?
use super::*;

#[test]
fn replacement_occurs_after_the_result_and_keeps_its_selected_receipt() {
    let rows = checked("29/replace_a_value");
    let paths = rows[0]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for (arm, path) in paths.iter().enumerate() {
        let h = &path["value"];
        let events = h["events"].as_array().unwrap();
        let turn = &h["turns"][0];
        let first = turn["start"].as_u64().unwrap() as usize;
        let joined = turn["end"].as_u64().unwrap() as usize;
        assert_eq!(joined, first + 2);
        let read = &events[first];
        assert_eq!(read["mode"], "Move");
        assert_eq!(read["source"]["slot"], 1 + arm);
        let save = &events[first + 1];
        assert_eq!(save["op"], "Save");
        assert_eq!(save["arm_value"], read["source"]["token"]);
        assert_eq!(save["choice"], turn["fork"]["extent"]);
        assert_eq!(save["input"]["From"], first);
        assert_eq!(save["row"], 4 + 2 * arm);
        if arm == 1 {
            assert_eq!(events[joined]["cause"], json!({"Replace":1}));
            assert_eq!(events[joined]["value"], 1);
        }
        let installed = joined + arm;
        let write = &events[installed];
        assert_eq!(write["op"], "Write");
        assert_eq!(write["target"]["slot"], 1);
        assert_eq!(write["row"], 7);
        assert_eq!(write["input"]["From"], first + 1);
        assert!(write.get("arm_value").is_none());
        let after = gap(h, 8);
        assert_eq!(after[1]["state"]["Full"], installed);
        assert_eq!(after[1]["read"], true);
        assert_eq!(after[2]["read"], false);
        assert_eq!(events.last().unwrap()["value"], installed);
    }
}

#[test]
fn the_arm_can_drop_a_local_while_the_result_waits() {
    let h = &checked("29/close_a_local")[0]["values"]["Ok"][0]["value"];
    let events = h["events"].as_array().unwrap();
    let join = h["turns"][0]["end"].as_u64().unwrap() as usize;
    assert_eq!(events[join - 2]["op"], "Save");
    assert_eq!(events[join - 2]["row"], 5);
    assert_eq!(events[join - 1]["cause"], json!({"Exit":4}));
    assert_eq!(events[join - 1]["row"], 6);
    assert_eq!(events[join]["cause"], json!({"Replace":1}));
    assert_eq!(events[join]["row"], 8);
    assert_eq!(events[join + 1]["input"]["From"], join - 2);
    assert_eq!(events[join + 1]["row"], 8);
}

#[test]
fn the_first_write_by_assignment_also_waits() {
    let rows = checked("29/first_store");
    for (i, r) in rows[1..].iter().enumerate() {
        for path in r["values"]["Ok"].as_array().unwrap() {
            let h = &path["value"];
            let events = h["events"].as_array().unwrap();
            let join = h["turns"][0]["end"].as_u64().unwrap() as usize;
            assert_eq!(events[join - 1]["op"], ["Save", "Write"][i]);
            let write = events.iter().position(|e| e["op"] == "Write").unwrap();
            assert_eq!(write, join - i);
            assert!(!events.iter().any(|e| e["cause"].get("Replace").is_some()));
            assert_eq!(events[write + 1]["receipt"], write);
        }
    }
}

#[test]
fn each_saved_value_on_the_assignment_path_goes_to_one_write() {
    for (name, index, saves) in [
        ("change_in_arm", 1, &[1, 1, 0][..]),
        ("change_in_arm", 2, &[1, 1, 1]),
        ("earlier_choice", 0, &[2, 2, 2, 2]),
        ("may_have_one", 1, &[1, 1, 1, 1]),
        ("after_show", 1, &[1, 1]),
        ("matched_value", 1, &[1, 1, 1]),
        ("replace_number", 0, &[1, 1]),
        ("replace_number", 1, &[1, 1, 1]),
    ] {
        let rows = checked(&format!("29/{name}"));
        let paths = rows[index]["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), saves.len());
        for (path, &count) in paths.iter().zip(saves) {
            let events = path["value"]["events"].as_array().unwrap();
            let saved = events.iter().enumerate().filter(|(_, e)| e["op"] == "Save");
            assert_eq!(saved.clone().count(), count);
            for (i, e) in saved {
                let uses = events.iter().filter(|x| x["input"]["From"] == i);
                assert_eq!(uses.clone().count(), 1);
                assert_eq!(uses.last().unwrap()["op"], "Write");
                assert!(e["arm_value"].is_object());
            }
        }
    }
    assert_eq!(
        ledger(&checked("29/kept_value")),
        [
            ("take", "Inside"),
            ("before", "Inside"),
            ("in_call", "Inside"),
            ("after", "Inside")
        ]
    );
}

#[test]
fn writing_s_precedes_the_end_of_b_only_for_the_binding() {
    let rows = checked("29/first_receipt");
    for (i, row) in rows.iter().enumerate() {
        let h = &row["values"]["Ok"][0]["value"];
        let es = h["events"].as_array().unwrap();
        let end = es
            .iter()
            .position(|e| e["cause"] == json!({"Exit":5}))
            .unwrap();
        let writes = es
            .iter()
            .enumerate()
            .filter(|(_, e)| e["target"]["slot"] == 4 && e["op"] == "Write")
            .collect::<Vec<_>>();
        let [(write, e)] = writes[..] else {
            panic!("one installation")
        };
        if i == 0 {
            assert_eq!(write + 1, end);
            assert_eq!(e["row"], 5);
        } else {
            assert_eq!(end + 1, write);
            assert_eq!(es[end - 1]["op"], "Save");
            assert_eq!(e["input"]["From"], end - 1);
            assert_eq!(e["row"], 18);
            assert_eq!(gap(h, 15)[4]["read"], false);
        }
        assert_eq!(gap(h, [9, 19][i])[4]["state"]["Full"], write);
    }
}

#[test]
fn a_choice_supplies_the_write_that_first_excludes_the_earlier_reference() {
    let rows = checked("29/flip");
    assert_eq!(
        ledger(&rows),
        [
            ("before", "Inside"),
            ("flip", "Inside"),
            ("after", "Inside")
        ]
    );
    for (i, path) in rows[1]["values"]["Ok"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let h = &path["value"];
        let turn = &h["turns"][0];
        let join = turn["end"].as_u64().unwrap() as usize;
        assert_eq!(h["events"][join - 1]["op"], "Save");
        assert_eq!(h["events"][join]["op"], "Write");
        assert_eq!(h["events"][join]["target"]["token"]["first"], 8);
        assert_eq!(h["events"][join]["row"], 12);
        assert_eq!(gap(h, if i == 0 { 9 } else { 11 })[1]["read"], true);
        assert_eq!(gap(h, 13)[1]["invalid"], json!({"Replace":join}));
        assert_eq!(gap(h, 13)[1]["read"], false);
        assert_eq!(gap(h, 13)[0]["state"], json!({"Full":join}));
    }
}

#[test]
fn movement_in_one_arm_can_agree_in_effect_with_a_later_write() {
    let rows = checked("29/ticket_back");
    for (i, row) in rows.iter().enumerate() {
        let paths = row["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), 3 - i);
        for (arm, path) in paths.iter().enumerate() {
            let h = &path["value"];
            let t = &h["turns"][0];
            let before = t["start"].as_u64().unwrap();
            let write = t["end"].as_u64().unwrap();
            let reference = gap(h, [11, 16][i]).as_array().unwrap().last().unwrap();
            let reason = if i == 0 && arm == 1 {
                json!({"Move":before})
            } else {
                json!({"Replace":write})
            };
            assert_eq!(reference["invalid"], reason);
            assert_eq!(reference["read"], false);
            assert!(!h["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["op"] == "Drop"));
        }
    }
}

#[test]
fn the_first_operand_can_have_moved_s_before_the_result_is_supplied() {
    let rows = checked("29/after_s_moves");
    let h = &rows[1]["values"]["Ok"][0]["value"];
    let open = gap(h, 7);
    assert_eq!(open[1]["read"], false);
    assert_eq!(open[1]["assign"], true);
    assert_eq!(gap(h, 12)[1]["read"], true);
    let es = h["events"].as_array().unwrap();
    let from = open[1]["state"]["Moved"].as_u64().unwrap() as usize;
    let call = es.iter().position(|e| e["op"] == "Call").unwrap();
    assert_eq!(es[call]["args"][0]["From"], from);
    assert_eq!(es[call + 1]["op"], "Save");
    assert_eq!(es[call + 1]["input"]["From"], call);
    assert!(call > from);
}

#[test]
fn a_reference_used_in_the_test_still_needs_the_date_of_the_receipt() {
    let rows = checked("29/when_s_changes");
    for (r, target, end) in [(&rows[1], 6, 9), (&rows[2], 14, 18), (&rows[3], 23, 27)] {
        let paths = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), 2);
        for path in paths {
            let h = &path["value"];
            let turn = &h["turns"][0];
            let join = turn["end"].as_u64().unwrap() as usize;
            let event = &h["events"][join];
            assert_eq!(event["op"], "Write");
            assert_eq!(event["target"]["token"]["first"], target);
            assert_eq!(event["row"], end);
            assert_eq!(gap(h, end + 1)[1]["invalid"], json!({"Replace":join}));
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends.len(), 1);
            assert!(ends[0]["after"].as_u64().unwrap() < turn["start"].as_u64().unwrap());
        }
    }
}

#[test]
fn a_subpattern_can_be_a_wildcard_without_binding_a_name() {
    let rows = checked("29/with_a_field");
    assert_eq!(
        ledger(&rows),
        [
            ("some", "Inside"),
            ("empty", "Inside"),
            ("choose", "Inside"),
            ("read", "Inside")
        ]
    );
    for (i, r) in rows.iter().enumerate() {
        let ways = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(ways.len(), 2);
        for (j, h) in ways.iter().enumerate() {
            let events = h["value"]["events"].as_array().unwrap();
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e["mode"] == "Discriminant")
                    .count(),
                1
            );
            assert_eq!(
                events.iter().filter(|e| !e["field"].is_null()).count(),
                usize::from(i == 3 && j == 0)
            );
        }
    }
}
