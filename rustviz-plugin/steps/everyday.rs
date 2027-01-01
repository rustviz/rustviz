//! A by-value receiver is the first saved argument. Check its
//! producer before and after the next argument has changed the slot.
use super::*;

#[test]
fn the_fallback_can_reinstall_the_receiver_while_its_old_value_waits() {
    let rows = checked("everyday/taking");
    assert_eq!(
        ledger(&rows),
        [
            ("refill", "Inside"),
            ("copy_first", "Inside"),
            ("fresh", "Inside"),
            ("star", "Inside"),
            ("message", "Inside"),
            ("fallback", "Inside"),
        ]
    );
    for (row, at, mode) in [(&rows[0], 3, "Move"), (&rows[1], 13, "Copy")] {
        let h = &row["values"]["Ok"];
        let e = h["events"].as_array().unwrap();
        assert_eq!(e[1]["mode"], mode);
        assert_eq!(e[1]["receipt"], 0);
        assert_eq!(gap(h, at)[0]["read"], mode == "Copy");
        assert_eq!(gap(h, at)[0]["assign"], true);
        let installed = e.iter().position(|v| v["op"] == "Write").unwrap();
        let call = e
            .iter()
            .position(|v| {
                v["definition"]
                    .as_str()
                    .is_some_and(|d| d.ends_with("::unwrap_or"))
            })
            .unwrap();
        assert!(1 < installed && installed < call);
        assert_eq!(e[installed]["target"]["slot"], 0);
        assert_eq!(e[call]["args"][0], json!({"From":1}));
        let next = e.iter().skip(call + 1).find(|v| v["op"] == "Read").unwrap();
        assert_eq!(next["receipt"], installed);
        assert_eq!(next["mode"], mode);
    }
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(rows[0]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 1);
    assert_eq!(
        h["events"].as_array().unwrap().last().unwrap()["cause"],
        json!({"Exit": 2})
    );
    let e = &rows[3]["values"]["Ok"]["events"];
    assert_eq!(e[1]["op"], "Load");
    assert_eq!(e[2]["args"], json!([{"From": 1},"Constant"]));
    let formals = rows[4]["proof"]["Ok"]["loans"]["formals"]
        .as_array()
        .unwrap();
    assert_eq!(formals.len(), 1);
    assert_eq!(formals[0]["argument"], 1);
    let e = &rows[5]["values"]["Ok"]["events"];
    assert_eq!(e[2]["mode"], "Move");
    assert_eq!(e[3]["mode"], "Move");
    assert_eq!(e[4]["args"], json!([{"From":2},{"From":3}]));
}

#[test]
fn self_has_to_be_the_value_itself_without_any_adjustment() {
    let rows = checked("everyday/by_value");
    let callers = rows
        .iter()
        .filter(|r| !r["name"].as_str().unwrap().contains("::"))
        .collect::<Vec<_>>();
    assert_eq!(callers.len(), 6);
    assert_eq!(callers[0]["decision"], "Inside");
    let e = &callers[0]["values"]["Ok"]["events"];
    assert_eq!(e[2]["mode"], "Move");
    assert_eq!(e[3]["op"], "Borrow");
    assert_eq!(e[5]["args"], json!([{"From":2},{"From":3}]));
    for r in &callers[1..5] {
        assert_eq!(r["decision"], "Outside", "{}", r["name"]);
        assert!(r["written"]["Err"].is_object());
    }
    for r in &callers[1..4] {
        assert_eq!(r["lowered"]["Err"]["reason"], "Call", "{}", r["name"]);
    }
    assert_eq!(callers[5]["decision"], "Inside");
    assert_eq!(callers[5]["values"]["Ok"]["events"][1]["mode"], "Copy");
}
