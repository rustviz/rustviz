//! A wildcard can require a region without requiring a value.
use super::*;

fn count(h: &Value, op: &str) -> usize {
    h["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == op)
        .count()
}

#[test]
fn the_single_candidate_neither_takes_nor_requires_a_value() {
    let cases = checked("33/already_gone");
    let h = &cases[1]["values"]["Ok"];
    assert!(h["turns"].is_null());
    assert_eq!(
        ops(h),
        [("Enter", 4), ("Read", 5), ("Call", 5), ("Mention", 6)]
    );
    assert!(h["events"][3]["receipt"].is_null());
    let ways = cases[2]["values"]["Ok"].as_array().unwrap();
    assert_eq!(ways.len(), 2);
    for (i, path) in ways.iter().enumerate() {
        let p = &path["value"];
        assert_eq!(count(p, "Read"), 2 - i);
        assert_eq!(count(p, "Mention"), 1);
        assert_eq!(count(p, "Drop"), i);
        let tag = p["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["op"] == "Mention")
            .unwrap();
        assert_eq!(tag["row"], 13);
        assert_eq!(tag["source"]["slot"], 1);
        assert_eq!(tag["receipt"], if i == 0 { Value::Null } else { json!(1) });
        assert_eq!(gap(p, 13)[1]["read"], false);
        assert_eq!(gap(p, 16)[1]["read"], false);
    }
}

#[test]
fn a_move_before_the_mention_can_still_be_legal() {
    let rows = checked("33/already_gone");
    let present = &rows[3]["values"]["Ok"];
    assert_eq!(gap(present, 19)[0]["take"], true);
    assert_eq!(present["events"][1]["receipt"], 0);
    assert_eq!(present["events"][2]["cause"]["Exit"], 0);
    let rows = checked("33/once_more");
    let ways = rows[1]["values"]["Ok"].as_array().unwrap();
    for (i, path) in ways.iter().enumerate() {
        let p = &path["value"];
        assert_eq!(count(p, "Mention"), 1);
        assert_eq!(gap(p, 5)[1]["take"], false);
        assert_eq!(gap(p, 10)[1]["read"], false);
        assert_eq!(gap(p, 11)[1]["read"], true);
        assert_eq!(gap(p, 11)[2]["read"], false);
        assert_eq!(count(p, "Drop"), i);
    }
    let rows = checked("33/through_a_group");
    for v in rows[1]["values"]["Ok"].as_array().unwrap() {
        let h = &v["value"];
        assert_eq!(count(h, "Mention"), 2);
        assert_eq!(count(h, "Read"), 2 + usize::from(v["via"][0]["arm"] == 0));
        assert_eq!(gap(h, 9)[1]["take"], false);
    }
    let rows = checked("33/another_name");
    let body = &rows[2];
    assert_eq!(body["decision"], "Inside");
    // The only use of s before take on the right leg is its
    // mention, but the use of r still prevents moving s there.
    let right = &body["values"]["Ok"][1]["value"];
    assert_eq!(gap(right, 11)[1]["take"], false);
    let added = membership(
        "mention_and_return",
        r#"
fn here(s:String){ match s { _=>() } }
fn one(n:i32,s:String){match n{0=>match s{_=>()},_=>()}}
fn condition(n:i32){if let _=n {}}
"#,
    );
    assert_eq!(
        ledger(&added),
        [
            ("here", "Inside"),
            ("one", "Inside"),
            ("condition", "Outside")
        ]
    );
}

#[test]
fn the_region_is_live_until_a_mention_of_its_holder() {
    let rows = checked("33/still_needed");
    let h = &rows[1]["values"]["Ok"];
    let k = h["shared"]["ends"][0]["after"].as_u64().unwrap() as usize;
    assert_eq!(h["events"][k]["op"], "Mention");
    assert_eq!(h["events"][k]["receipt"], 2);
    assert_eq!(gap(h, 6)[0]["exclusive"], false);
    assert_eq!(gap(h, 7)[0]["exclusive"], true);
    let paths = rows[2]["values"]["Ok"].as_array().unwrap();
    for (i, v) in paths.iter().enumerate() {
        let p = &v["value"];
        let end = &p["shared"]["ends"][0];
        assert_eq!(gap(p, 12)[1]["exclusive"], false);
        assert_eq!(gap(p, 15)[1]["exclusive"], true);
        if i == 0 {
            let k = end["after"].as_u64().unwrap() as usize;
            assert_eq!(p["events"][k]["op"], "Mention");
            assert_eq!(gap(p, 13)[1]["exclusive"], false);
        } else {
            assert_eq!(end["turn"], 0);
            assert_eq!(end["departed"][0]["uses"][0]["first"], 13);
            assert_eq!(count(p, "Mention"), 0);
        }
    }
}

#[test]
fn the_inner_arm_still_has_its_own_end() {
    let rows = checked("33/the_only_arm");
    let cases = rows[2]["values"]["Ok"].as_array().unwrap();
    for path in cases {
        let h = &path["value"];
        assert_eq!(count(h, "Mention"), 1);
        assert_eq!(h["turns"].as_array().unwrap().len(), 1);
        let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
        assert_eq!(h["events"][end]["row"], 10);
        assert_eq!(h["events"][end]["cause"]["Test"]["turn"], 0);
    }
}
