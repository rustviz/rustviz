//! Each chosen name supplies one read on its own path. A
//! caller has to allow for all the inputs of the signature.
use super::*;

fn copies(body: &Value, expected: &[(usize, u64)]) {
    assert_eq!(body["decision"], "Inside");
    let visits = body["values"]["Ok"].as_array().unwrap();
    let proofs = body["proof"]["Ok"].as_array().unwrap();
    assert_eq!(
        (visits.len(), proofs.len()),
        (expected.len(), expected.len())
    );
    for ((h, p), &(slot, row)) in visits.iter().zip(proofs).zip(expected) {
        assert_eq!(h["via"], p["via"]);
        let events = h["value"]["events"].as_array().unwrap();
        let mut transfers = events.iter().filter(|e| e["op"] == "Return");
        let ret = transfers.next().unwrap();
        assert!(transfers.next().is_none());
        let read = &events[ret["input"]["From"].as_u64().unwrap() as usize];
        assert_eq!(read["op"], "Read");
        assert_eq!(read["mode"], "Copy");
        assert_eq!(read["source"]["slot"], slot);
        assert_eq!(read["source"]["token"], ret["arm_value"]);
        assert_eq!(ret["row"], row);
        let enter = &events[read["receipt"].as_u64().unwrap() as usize];
        assert_eq!(enter["op"], "Enter");
        assert_eq!(enter["slot"], slot);
        let proof = &p["value"]["loans"];
        assert_eq!(proof["issues"], json!({}));
        let flow = one_definition(&proof["flows"]["0"]).as_array().unwrap();
        assert_eq!(
            flow[0],
            one_definition(&proof["flows"][(slot + 1).to_string()])[1]
        );
        assert_eq!(flow.last().unwrap(), &proof["promise"][0]);
    }
}

#[test]
fn one_reference_returns_and_both_arguments_are_required() {
    let rows = checked("53/choose_reference");
    copies(&rows[0], &[(0, 5), (1, 7)]);
    let h = &rows[1]["values"]["Ok"];
    let src = include_str!("53/choose_reference.rs");
    // Keep the later move on 16 meaningful by giving the new
    // binding the same name. A separate move into a fresh name
    // also gets E0382 at the old use of b.
    for name in ["a", "b"] {
        let rebind = format!("let {name} = {name};");
        check_insertion(src, 15, &rebind, false, &[("E0505", 15, 14)]);
        check_insertion(src, 16, &rebind, true, &[]);
    }
    check_edit(src, h, 16, 0, "take", "let moved = a;", &[]);
    check_edit(src, h, 16, 2, "read", "let again = result;", &[]);
    check_edit(
        src,
        h,
        17,
        2,
        "read",
        "let again = result;",
        &[("E0505", 16, 14)],
    );
}

#[test]
fn reading_a_number_and_returning_its_address_are_distinct() {
    let rows = checked("53/larger_number");
    copies(&rows[0], &[(0, 4), (1, 4)]);
    copies(&rows[2], &[(1, 15), (2, 15)]);
    copies(&rows[3], &[(1, 20), (2, 21)]);
    for path in rows[0]["values"]["Ok"].as_array().unwrap() {
        let events = path["value"]["events"].as_array().unwrap();
        let slots: Vec<_> = events
            .iter()
            .filter(|e| e["op"] == "Load")
            .map(|e| e["source"]["slot"].as_u64().unwrap())
            .collect();
        assert_eq!(slots, [0, 1]);
    }
}

#[test]
fn a_second_occurrence_of_the_same_name_has_its_own_edge() {
    let rows = checked("53/three_inputs");
    copies(&rows[0], &[(1, 5), (2, 6), (3, 7)]);
    copies(&rows[1], &[(2, 13), (3, 15), (2, 17)]);
}

#[test]
fn an_input_can_outlive_the_result_and_supply_it_via_a_local() {
    let rows = checked("53/returned_bound");
    copies(&rows[0], &[(1, 4), (2, 4)]);
    assert_eq!(
        rows[0]["proof"]["Ok"][0]["value"]["loans"]["assumptions"],
        json!([[2, 1]])
    );
    assert_eq!(rows[1]["decision"], "Inside");
    let saved = &rows[2];
    assert_eq!(saved["decision"], "Inside");
    let paths = saved["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for (v, path) in paths.iter().enumerate() {
        let h = &path["value"];
        let events = &h["events"];
        assert_eq!(events[4]["source"]["slot"], v + 1);
        assert_eq!(events[5]["input"], json!({"From": 4}));
        let saved = &h["shared"]["references"]["5"];
        assert_eq!(saved["slot"], 3);
        assert_eq!(saved["origin"], json!({"Parameter": v + 1}));
        assert_eq!(events[7]["receipt"], 5);
        assert_eq!(events[8]["op"], "Return");
        assert_eq!(events[8]["input"], json!({"From": 7}));
        assert_eq!(h["shared"]["loans"], json!({}));
    }
}
