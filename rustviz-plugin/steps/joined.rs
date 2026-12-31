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
            ("from_mutable", "Outside"),
            ("escapes", "Outside"),
            ("together", "Outside"),
            ("read", "Inside"),
            ("across", "Outside"),
            ("ends_here", "Inside")
        ]
    );
    for (n, reason) in [(1, "Call"), (2, "Type"), (3, "Generic"), (5, "Branch")] {
        assert_eq!(rows[n]["written"]["Err"]["reason"], reason);
    }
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
