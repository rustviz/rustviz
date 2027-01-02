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

#[test]
fn private_tag_tests_do_not_introduce_source_ways() {
    let rows = checked("113/tariff");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let paths = |n: &str| {
        rows.iter().find(|r| r["name"] == n).unwrap()["values"]["Ok"]
            .as_array()
            .unwrap()
    };
    let bill = |n: &str, i: usize| &paths(n)[i]["value"]["parts"]["ladders"]["0"];
    assert_eq!(bill("one", 0), &json!({"0":{"Fields":[2]}}));
    assert_eq!(bill("one", 1), &json!({"1":"Whole","2":"Whole"}));
    assert_eq!(paths("extra").len(), 4);
    assert_eq!(
        bill("extra", 3),
        &json!({"0":{"Fields":[1,2]},"1":{"Fields":[4]},"2":{"Fields":[]}})
    );
    // The untracked second field has the enclosing enum flag. A
    // move elsewhere makes the field tracked. The earlier test
    // excludes its initialization on the contradictory prefix.
    assert_eq!(bill("two_tests", 0), &json!({"0":{"Fields":[2]}}));
    assert_eq!(bill("two_moves", 0), &json!({"0":{"Fields":[]}}));
    assert_eq!(bill("two_moves", 2), &json!({"0":{"Fields":[1]}}));
    let p = page::draw("113/tariff");
    let doc = roxmltree::Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, style, ways, mixed) in [
        ("16", Some("true"), Some("3"), None),
        ("27", None, None, None),
        ("37", Some("may"), Some("9"), Some("8")),
        ("44", Some("true"), Some("3"), None),
        ("57", Some("true"), Some("1"), None),
        ("66", None, None, None),
        ("70", Some("true"), Some("4"), None),
    ] {
        let mut dots = doc.descendants().filter(|m| {
            m.attribute("data-rv-kind") == Some("dot")
                && m.attribute("data-rv-line") == Some(row)
                && m.attribute("data-rv-label") == Some("ticket")
        });
        let dot = dots.next().unwrap();
        assert!(dots.next().is_none());
        assert_eq!(dot.attribute("data-rv-drop"), style);
        assert_eq!(dot.attribute("data-rv-drop-ways"), ways);
        assert_eq!(dot.attribute("data-rv-drop-mixed"), mixed);
    }
}

#[test]
fn one_heading_keeps_each_downcast_and_its_receiving_token() {
    for (file, line, arrows) in [
        (
            "113/envelopes",
            "15",
            [
                ("id", "(Some).id"),
                ("name", "(Some).name"),
                ("text", "(Some).text"),
            ],
        ),
        (
            "113/postcards",
            "18",
            [
                ("to", "(Letter/to)"),
                ("title", "(Letter/title)"),
                ("number", "(Letter/number)"),
            ],
        ),
    ] {
        let page = page::draw(file);
        let doc = roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        assert!(!doc
            .descendants()
            .any(|n| n.attribute("data-rv-kind") == Some("header")
                && n.attribute("data-rv-label")
                    .is_some_and(|s| s.starts_with("mail ("))));
        for (to, spelling) in arrows {
            let a = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some("arrow")
                        && m.attribute("data-rv-line") == Some(line)
                        && m.attribute("data-rv-label") == Some("mail")
                        && m.attribute("data-rv-to-label") == Some(to)
                })
                .unwrap();
            let label = format!("mail {spelling}");
            assert!(a
                .children()
                .any(|n| n.has_tag_name("text") && n.text() == Some(&label)));
            let d: serde_json::Value =
                serde_json::from_str(a.attribute("data-rv-details").unwrap()).unwrap();
            assert!(d["items"][0]["text"].as_str().unwrap().contains(&label));
            assert_eq!(d["pieces"].as_array().unwrap().len(), 2);
        }
    }
}

#[test]
fn a_save_can_wait_for_a_pattern_frame_to_close() {
    let rows = checked("130/waiting_arms");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    for (name, end, delivery) in [
        ("assign", Some("Drop"), "Write"),
        ("update", Some("Retire"), "Write"),
        ("write_through", None, "Store"),
        ("replace", None, "WriteField"),
    ] {
        let h = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"];
        assert_eq!(h.as_array().unwrap().len(), 2);
        for i in 0..2 {
            let v = &h[i]["value"];
            let turn = &v["turns"][0];
            let e = v["events"].as_array().unwrap();
            let save = e.iter().position(|x| x["op"] == "Save").unwrap();
            let join = turn["end"].as_u64().unwrap() as usize;
            if i == 0 {
                let closing = &v["closes"][1];
                assert_eq!(closing["slots"], json!([2]));
                assert_eq!(closing["cut"], join);
                assert_eq!(join, save + 1 + usize::from(end.is_some()));
                if let Some(op) = end {
                    assert_eq!(e[save + 1]["op"], op);
                }
            } else {
                assert_eq!(join, save + 1);
            }
            let store = if name == "replace" {
                assert_eq!(e[join]["op"], "Drop");
                &e[join + 1]
            } else {
                &e[join]
            };
            assert_eq!(store["op"], delivery);
            assert_eq!(store["input"]["From"], save);
        }
    }
}

#[test]
fn indirect_pattern_checks_the_tag_before_receiving_a_part() {
    let rows = checked("131/inspect_option");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let paths = |name: &str| {
        rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
            .as_array()
            .unwrap()
    };
    for name in ["read", "append", "explicit"] {
        let ways = paths(name);
        assert_eq!(ways.len(), 2);
        for (i, way) in ways.iter().enumerate() {
            let e = &way["value"]["events"];
            let turn = &way["value"]["turns"][0];
            assert_eq!(turn["start"], 2);
            assert_eq!(turn["input"], json!({"From":1}));
            assert_eq!(e[1]["op"], "Load");
            assert_eq!(e[1]["source"]["token"], turn["fork"]["test"]);
            assert_eq!(e[1]["result"]["Whole"]["name"], "Option<String>");
            if i == 0 {
                assert_eq!(e[2]["field"]["path"], json!([1, 0]));
                assert_eq!(e[2]["source"]["receiver"], e[3]["target"]["token"]);
                assert_eq!(e[2]["source"]["token"], e[1]["source"]["token"]);
                if name == "read" {
                    assert_eq!(e[2]["op"], "Read");
                    assert_eq!(e[2]["mode"], "Share");
                } else {
                    assert_eq!(e[2]["op"], "Borrow");
                    assert_eq!(e[2]["access"], json!({"kind":"Mutable","through":true}));
                }
            } else {
                assert_eq!(e.as_array().unwrap().len(), 2);
            }
        }
    }
    let ends = &paths("later")[1]["value"]["shared"]["ends"];
    assert_eq!(ends[0]["turn"], 0);
    assert_eq!(ends[0]["departed"][0]["slot"], 1);
}

#[test]
fn indirect_pattern_separates_the_real_arm_demands_from_the_default() {
    let rows = checked("131/scrutinize");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    for name in ["complete", "open"] {
        for way in rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
            .as_array()
            .unwrap()
        {
            let h = &way["value"];
            assert_eq!(h["events"][4]["op"], "Load");
            assert_eq!(h["shared"]["ends"][0]["after"], 4);
            assert!(h["shared"]["ends"][0].get("turn").is_none());
        }
    }
    let number =
        &rows.iter().find(|r| r["name"] == "number").unwrap()["values"]["Ok"][1]["value"]["events"];
    assert_eq!(number[1]["op"], "Load");
    assert_eq!(number[2]["op"], "Load");
    assert_eq!(number[1]["source"]["token"], number[2]["source"]["token"]);
    assert_ne!(
        number[1]["source"]["receiver"],
        number[2]["source"]["receiver"]
    );
}

#[test]
fn a_star_belongs_to_the_subject_even_for_an_unselected_arm() {
    let rows = checked("132/starred");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let events = |name: &str, i: usize| {
        let h = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"][i]["value"];
        assert_eq!(h["turns"][0]["input"], json!({"From":1}));
        let e = &h["events"];
        assert_eq!(e[1]["op"], "Load");
        assert!(e[1]["source"].get("receiver").is_none());
        e
    };
    for (name, arm, op) in [
        ("by_name", 0, "Read"),
        ("by_number", 0, "Load"),
        ("grouped", 0, "Borrow"),
        ("change", 1, "Borrow"),
        ("fallback", 1, "Load"),
    ] {
        let e = events(name, arm);
        assert_eq!(e[2]["op"], op);
        assert_eq!(e[2]["source"]["token"], e[1]["source"]["token"]);
        assert_eq!(e[2]["source"]["receiver"], e[3]["target"]["token"]);
        if name == "fallback" || name == "change" {
            assert!(e[2].get("field").is_none());
        } else {
            assert_eq!(e[2]["field"]["path"], json!([1, 0]));
        }
    }
    for i in 0..2 {
        let e = events("grouped", i);
        let name = e[1]["source"]["token"]["last"].as_u64().unwrap();
        assert_eq!(e[1]["row"], name + 1);
        if i == 0 {
            assert_eq!(e[2]["row"], name + 2);
        }
    }
    let paired = events("pair", 1);
    assert_eq!(paired[2]["field"]["path"], json!([1, 0, 0]));
    assert_eq!(paired[4]["field"]["path"], json!([1, 0, 1]));
}

#[test]
fn the_test_precedes_any_new_access_from_a_pattern() {
    let rows = checked("133/pointed_test");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    for (name, receipt, turn) in [
        ("through", 2, 0usize),
        ("through_star", 2, 0),
        ("both", 5, 0),
        ("on_one", 6, 1),
        ("indirect_projected", 3, 1),
    ] {
        let ways = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"];
        let mut count = 0;
        for way in ways.as_array().unwrap() {
            let h = &way["value"];
            let refs = &h["shared"]["references"];
            let Some(r) = refs.get(receipt.to_string()) else {
                continue;
            };
            let k = h["turns"][turn]["input"]["From"].as_u64().unwrap();
            assert_eq!(h["events"][k as usize]["op"], "Load");
            assert_eq!(r["lost"], json!({"Read":k}));
            count += 1;
        }
        assert_eq!(count, if name == "on_one" { 6 } else { 2 });
    }
    for name in ["copy_field", "copy_first"] {
        let h = &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"];
        let e = &h["events"];
        assert_eq!(e[2]["op"], "Borrow");
        assert_eq!(e[5]["op"], "Read");
        assert_ne!(e[2]["receipt"], e[5]["receipt"]);
        assert_eq!(h["shared"]["references"]["3"]["lost"], json!({"Read":5}));
    }
}

#[test]
fn one_subject_has_two_closing_positions() {
    let rows = checked("137/by_address");
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    let function = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let ways = |name: &str| function(name)["values"]["Ok"].as_array().unwrap();
    for (name, read, end) in [
        ("conditional", 3, 1),
        ("name", 3, 1),
        ("unused", 3, 1),
        ("split", 4, 3),
    ] {
        let root = &function(name)["written"]["Ok"]["bindings"][end];
        let token = &root["token"];
        assert_eq!(root["name"], "&");
        assert!(root["subject"].is_object());
        assert_eq!(token["start"].as_u64().unwrap() + 1, token["end"]);
        for w in ways(name) {
            let h = &w["value"];
            let e = &h["events"];
            assert_eq!(e[read - 2]["op"], "Borrow");
            assert_eq!(e[read - 1]["target"]["token"], *token);
            assert_eq!(e[read]["op"], "Load");
            assert_eq!(e[read]["receipt"], read - 1);
            assert_eq!(e[read]["source"]["slot"], end);
            assert_eq!(h["turns"][0]["input"]["From"], read);
            assert_eq!(
                h["closes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|c| c["slots"] == json!([end]))
                    .count(),
                1
            );
            assert!(h["gaps"].as_array().unwrap().iter().all(|g| {
                g["active"].as_array().map_or_else(
                    || g["slots"].as_array().unwrap().len() <= end,
                    |slots| !slots.contains(&json!(end)),
                )
            }));
        }
    }
    let h = |i: usize| &ways("conditional")[i]["value"];
    let yes = &h(0)["events"];
    let no = &h(1)["events"];
    assert_eq!(yes[4]["receipt"], 2);
    assert_eq!(yes[4]["access"]["through"], true);
    assert_eq!(yes[4]["field"]["path"], json!([1, 0]));
    assert_eq!(
        h(0)["gaps"][1]["subjects"],
        json!({"1":[{"issue":4,"by":{"Named":{"slot":2,"receipt":5}}}]})
    );
    assert_eq!(yes[9]["op"], "Retire");
    assert_eq!(yes[9]["slot"], 2);
    assert_eq!(yes[10]["op"], "Retire");
    assert_eq!(yes[10]["slot"], 1);
    assert_eq!(no[4]["op"], "Retire");
    assert_eq!(no[4]["slot"], 1);
    assert_eq!(no[4]["row"], yes[10]["row"]);
    assert_eq!(no[5]["op"], "Build");
    for w in ways("split") {
        let e = w["value"]["events"].as_array().unwrap();
        let i = e.iter().position(|x| x["op"] == "Inspect").unwrap();
        assert_eq!(e[i]["slot"], 2);
        assert_eq!(e[i + 1]["op"], "Retire");
        assert_eq!(e[i + 1]["slot"], 3);
        assert_eq!(e[i + 2]["op"], "Borrow");
    }
    for w in ways("together") {
        let closes = w["value"]["closes"].as_array().unwrap();
        let n = closes.len();
        assert_eq!(closes[n - 3]["slots"], json!([4]));
        assert_eq!(closes[n - 2]["slots"], json!([2]));
        assert_eq!(closes[n - 3]["cut"], closes[n - 2]["cut"]);
    }
}
