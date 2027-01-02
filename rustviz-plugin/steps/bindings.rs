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
