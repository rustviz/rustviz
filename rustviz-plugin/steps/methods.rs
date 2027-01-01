//! Compare what survives a method with its exact interface. All
//! occurrences below come from the driver, including private grants.
use super::*;

#[test]
fn clear_can_finish_its_own_borrow_and_an_older_one() {
    let records = checked("methods/clear");
    assert_eq!(
        ledger(&records),
        [
            ("restart", "Inside"),
            ("direct", "Inside"),
            ("again", "Inside")
        ]
    );
    for (i, expected) in [
        (0, vec![(3, 4), (2, 5), (5, 5)]),
        (1, vec![(10, 11), (12, 12)]),
        (2, vec![(18, 19), (20, 20), (17, 21), (21, 21)]),
    ] {
        let h = &records[i]["values"]["Ok"];
        let events = ops(h);
        let ends = h["shared"]["ends"]
            .as_array()
            .unwrap()
            .iter()
            .map(|end| {
                let issue = events[end["issue"].as_u64().unwrap() as usize];
                let last = events[end["after"].as_u64().unwrap() as usize];
                assert_eq!((issue.0, last.0), ("Borrow", "Complete"));
                (issue.1, last.1)
            })
            .collect::<Vec<_>>();
        assert_eq!(ends, expected);
    }
    let h = &records[0]["values"]["Ok"];
    // The next line is 5 just before clear, then 6 just after.
    assert_eq!(gap(h, 5)[0]["read"], false);
    assert_eq!(gap(h, 5)[1]["through"]["write"], true);
    assert_eq!(gap(h, 5)[2]["read"], true);
    assert_eq!(gap(h, 6)[0]["exclusive"], true);
    let call = gap(h, 6)[2]["invalid"]["Activation"].as_u64().unwrap();
    assert_eq!(ops(h)[call as usize], ("Call", 5));
    assert_eq!(gap(&records[2]["values"]["Ok"], 21)[0]["read"], false);
}

#[test]
fn append_has_two_activations_and_two_independent_formals() {
    let records = checked("methods/waiting_methods");
    let both = records.iter().find(|r| r["name"] == "both").unwrap();
    let h = &both["values"]["Ok"];
    assert_eq!(h["events"][2]["access"]["kind"], "Reserved");
    assert_eq!(h["events"][3]["access"]["kind"], "Mutable");
    assert_eq!(h["shared"]["forwarded"]["3"][0]["kind"], "Reserved");
    let proof = &both["proof"]["Ok"]["loans"];
    let args = &proof["formals"].as_array().unwrap()[..2];
    assert_eq!(args[0]["argument"], 0);
    assert_eq!(args[1]["argument"], 1);
    assert_eq!(args[0]["call"], args[1]["call"]);
    assert_ne!(args[0]["region"], args[1]["region"]);
    let at = &args[0]["at"];
    let activations = proof["activations"].as_object().unwrap().values();
    assert_eq!(activations.filter(|p| *p == at).count(), 2);
    let waiting = &records[1]["values"]["Ok"];
    assert_eq!(gap(waiting, 9)[0]["read"], true);
    assert_eq!(gap(waiting, 9)[0]["exclusive"], false);
    assert_eq!(
        waiting["shared"]["at_reservation"]["4"],
        json!([
            {"issue": 1, "by": {"Named": {"slot": 1, "receipt": 2}}}
        ])
    );
}

#[test]
fn a_written_mutable_address_and_a_reservation_can_wait_for_the_same_call() {
    let records = checked("methods/interfaces");
    let both = records.iter().find(|r| r["name"] == "two_inputs").unwrap();
    let h = &both["values"]["Ok"];
    let events = ops(h);
    // view and old are the two older readers. The method takes
    // &self but the caller wrote &mut *item to supply it.
    assert_eq!(gap(h, 49)[2]["read"], true);
    let issue = gap(h, 50)[2]["invalid"]["Borrow"].as_u64().unwrap() as usize;
    assert_eq!(events[issue], ("Borrow", 49));
    assert_eq!(h["events"][issue]["access"]["kind"], "Mutable");
    assert_eq!(
        h["shared"]["forwarded"][issue.to_string()][0]["kind"],
        "Shared"
    );
    for row in [50, 51] {
        let slots = gap(h, row);
        assert_eq!(slots[0]["read"], false);
        assert_eq!(slots[1]["read"], true);
        assert_eq!(slots[1]["through"]["write"], false);
        assert_eq!(slots[2]["read"], false);
        assert_eq!(slots[3]["read"], true);
    }
    let call = gap(h, 53)[3]["invalid"]["Activation"].as_u64().unwrap() as usize;
    assert_eq!(events[call], ("Call", 52));
}

#[test]
fn either_reader_can_exclude_a_borrowed_result_or_a_pointer_taken_as_self() {
    let rows = checked("methods/method_limits");
    let callers = rows
        .iter()
        .filter(|r| !r["name"].as_str().unwrap().contains("::"))
        .collect::<Vec<_>>();
    assert_eq!(callers.len(), 10);
    assert_eq!(callers[0]["decision"], "Inside");
    assert_eq!(callers[9]["decision"], "Inside");
    assert_eq!(callers[5]["name"], "takes_card");
    assert_eq!(callers[5]["decision"], "Inside");
    let taken = &callers[5]["values"]["Ok"];
    assert_eq!(taken["events"][1]["mode"], "Move");
    assert_eq!(taken["events"][2]["args"], json!([{"From":1}]));
    let conversion = callers[7];
    assert_eq!(conversion["name"], "conversion");
    assert_eq!(conversion["decision"], "Inside");
    assert_eq!(conversion["values"]["Ok"]["shared"]["slices"], json!([1]));
    assert_eq!(
        conversion["proof"]["Ok"]["loans"]["slices"]["1"]["at"],
        json!([0, 4])
    );
    for i in [3, 4, 8] {
        assert_eq!(callers[i]["decision"], "Inside", "{}", callers[i]["name"]);
        assert!(callers[i]["proof"]["Ok"].is_object());
    }
    for (i, reason) in [(1, "Call"), (2, "Type"), (6, "Call")] {
        let r = callers[i];
        assert_eq!(r["decision"], "Outside", "{}", r["name"]);
        assert!(r["written"]["Err"].is_object());
        assert_eq!(r["lowered"]["Err"]["reason"], reason, "{}", r["name"]);
    }
}
