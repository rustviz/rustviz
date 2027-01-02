//! The order of installation comes from the pattern. Columns and
//! name resolution have to retain the original written order.
use super::*;

#[test]
fn installed_from_left_to_right_with_the_inner_names_first() {
    let rows = checked("110/catalogue");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let function = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let history = |n: &str| &function(n)["values"]["Ok"];
    let keep = history("keep");
    let e = &keep["events"];
    let names = &function("keep")["written"]["Ok"]["bindings"];
    for (i, (slot, path)) in [(2, json!([1, 0])), (3, json!([1, 1])), (1, json!([1]))]
        .into_iter()
        .enumerate()
    {
        let k = 1 + 2 * i;
        assert_eq!(e[k]["op"], "Borrow");
        assert_eq!(e[k]["field"]["path"], path);
        assert_eq!(e[k]["source"]["receiver"], names[slot]["token"]);
        assert_eq!(e[k]["row"], e[k]["source"]["token"]["first"]);
        assert_eq!(e[k + 1]["target"]["slot"], slot);
        assert_eq!(e[k + 1]["input"]["From"], k);
    }
    let rename = &history("rename")["events"];
    assert_eq!(rename[1]["mode"], "Move");
    assert_eq!(rename[1]["field"]["path"], json!([1]));
    assert_eq!(rename[3]["op"], "Borrow");
    assert_eq!(rename[3]["field"]["path"], json!([0]));
    let last = &history("take_last")["events"];
    assert_eq!(last[1]["mode"], "Copy");
    assert_eq!(last[3]["field"]["path"], json!([2]));
    assert_eq!(last[3]["mode"], "Move");
    let value = &history("sum")["events"];
    for k in [1, 3] {
        assert_eq!(value[k]["op"], "Load");
        assert_eq!(history("append")["events"][k]["op"], "Borrow");
    }
    let mark = history("mark")["events"].as_array().unwrap();
    assert_eq!(mark.iter().filter(|e| e["mode"] == "Move").count(), 1);
    assert_eq!(mark.iter().filter(|e| e["op"] == "Mention").count(), 1);

    let no_test = history("no_test")["events"].as_array().unwrap();
    assert_eq!(no_test.iter().filter(|e| e["op"] == "Mention").count(), 3);
    assert_eq!(no_test.iter().filter(|e| e["op"] == "Read").count(), 1);
    let ways = history("cite").as_array().unwrap();
    assert_eq!(ways.len(), 2);
    let mut count = vec![];
    for visit in ways {
        let issues: Vec<_> = visit["value"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["op"] == "Borrow")
            .collect();
        count.push(issues.len());
        if let [a, b] = issues.as_slice() {
            assert_eq!(a["source"]["token"], b["source"]["token"]);
            assert_ne!(a["source"]["receiver"], b["source"]["receiver"]);
        }
    }
    assert_eq!(count, [2, 0]);
    let page = page::draw("110/catalogue");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["drawn"] == true));
}

#[test]
fn the_arm_receives_after_selection_and_ends_after_its_body() {
    let rows = checked("111/arms");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let history = |n: &str| &rows.iter().find(|r| r["name"] == n).unwrap()["values"]["Ok"];
    let receipt = history("receipt").as_array().unwrap();
    assert_eq!(receipt.len(), 2);
    for (i, v) in receipt.iter().enumerate() {
        let h = &v["value"];
        let t = &h["turns"][0];
        let e = &h["events"];
        let start = t["start"].as_u64().unwrap() as usize;
        assert_eq!(e[start - 1]["op"], "Read");
        assert_eq!(e[start]["op"], "Borrow");
        let source = &e[start]["source"];
        assert_eq!(source["token"], e[start - 1]["source"]["token"]);
        assert_eq!(source["receiver"], e[start + 1]["target"]["token"]);
        assert_eq!(e[start]["row"], source["arrival"]["first"]);
        assert_ne!(source["token"]["first"], e[start]["row"]);
        assert_eq!(e[start + 1]["target"]["slot"], i + 2);
        let closes = &h["closes"];
        assert_eq!(closes[0]["slots"], json!([i + 2]));
        assert_eq!(closes[0]["cut"], t["end"]);
        assert_eq!(
            closes[0]["block"]["end"],
            t["fork"]["arms"][i]["body"]["end"]
        );
    }
    let h = history("open");
    let closes = &h["closes"];
    assert_eq!(closes[0]["slots"], json!([3]));
    assert_eq!(closes[1]["slots"], json!([1, 2]));
    assert_eq!(closes[0]["block"]["end"], closes[1]["block"]["end"]);
    for i in 0..2 {
        let cut = closes[i]["cut"].as_u64().unwrap() as usize;
        assert_eq!(h["events"][cut - 1]["cause"]["Exit"], [3, 1][i]);
    }
    let h = history("renamed");
    let end = h["closes"][0]["cut"].as_u64().unwrap() as usize;
    assert_eq!(h["events"][end - 1]["op"], "Return");
    for visit in history("caption").as_array().unwrap() {
        let e = visit["value"]["events"].as_array().unwrap();
        assert_eq!(e[e.len() - 2]["op"], "Return");
        assert_eq!(e[e.len() - 1]["op"], "Retire");
    }
    let page = page::draw("111/arms");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["drawn"] == true));
}

#[test]
fn both_arguments_survive_the_alias() {
    let rows = checked("112/outcomes");
    assert_eq!(rows.len(), 6);
    assert!(
        rows[..5].iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let choose = &rows[0]["written"]["Ok"];
    assert_eq!(
        choose["tail"]["ty"]["Whole"]["name"],
        "Result<String, Failure>"
    );
    for (i, name) in ["Ok", "Err"].into_iter().enumerate() {
        let e = rows[0]["values"]["Ok"][i]["value"]["events"]
            .as_array()
            .unwrap();
        let constructor = e
            .iter()
            .find_map(|e| e["shape"]["constructor"].get("Variant"))
            .unwrap();
        assert_eq!(constructor["index"], i);
        assert_eq!(constructor["name"], name);
    }
    let names = &rows[2]["written"]["Ok"]["bindings"];
    assert_eq!(names[0]["ty"]["Whole"]["name"], "crate::Result");
    assert_eq!(
        names[1]["ty"]["Whole"]["name"],
        "Result<crate::Result, Failure>"
    );
    let values = &rows[4]["values"]["Ok"]["events"];
    assert_eq!(values[1]["mode"], "Copy");
    assert_eq!(values[3]["mode"], "Copy");
    let page = page::draw("112/outcomes");
    assert_eq!(
        page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["drawn"] == true)
            .count(),
        5
    );
    for reading in ["written", "lowered"] {
        assert_eq!(rows[5][reading]["Err"]["reason"], "Type");
    }
}
