//! A destination can receive one of several values without ever
//! being available inside the initializer.
use super::*;

#[test]
fn the_arms_supply_one_binding_and_the_later_use_needs_this_receipt() {
    let rows = checked("23/choose_one");
    let visits = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 2);
    for (i, visit) in visits.iter().enumerate() {
        let h = &visit["value"];
        let events = h["events"].as_array().unwrap();
        let first = h["turns"][0]["start"].as_u64().unwrap() as usize;
        let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
        assert_eq!(end - first, 2);
        let source = &events[first];
        let delivery = &events[first + 1];
        assert_eq!(source["source"]["slot"], 1 + i);
        assert_eq!(source["mode"], "Move");
        assert_eq!(delivery["op"], "Write");
        assert_eq!(delivery["target"]["slot"], 3);
        assert_eq!(delivery["target"]["token"]["first"], 5);
        assert_eq!(delivery["arm_value"], source["source"]["token"]);
        assert_eq!(delivery["row"], 6 + i * 2);
        assert_eq!(delivery["input"]["From"], first);
        assert_eq!(gap(h, 6 + i as u64 * 2).as_array().unwrap().len(), 3);
        let joined = gap(h, 10);
        for s in [1, 2] {
            assert_eq!(joined[s]["read"], false);
        }
        assert_eq!(joined[1 + i]["state"]["Moved"], first);
        assert_eq!(joined[2 - i]["state"]["Full"], 2 - i);
        assert_eq!(joined[3]["state"]["Full"], first + 1);
        assert_eq!(joined[3]["read"], true);
        assert_eq!(joined[3]["take"], false);
        assert_eq!(events[end]["op"], "Read");
        assert_eq!(events[end]["receipt"], first + 1);
        let drops = events
            .iter()
            .filter_map(|e| e["cause"]["Exit"].as_u64())
            .collect::<Vec<_>>();
        assert_eq!(drops, [2 - i as u64]);
    }
}

#[test]
fn a_delivery_precedes_the_arm_locals_destruction() {
    let rows = checked("23/arm_ends");
    for (f, op) in [(1, "Write"), (2, "Return")] {
        for path in rows[f]["values"]["Ok"].as_array().unwrap() {
            let h = &path["value"];
            let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
            let done = &h["events"][end - 2];
            assert_eq!(done["op"], op);
            let leaf = done["arm_value"]["last"].as_u64().unwrap();
            assert_eq!(h["events"][end - 1]["op"], "Drop");
            assert_eq!(h["events"][end - 1]["row"], leaf + 1);
            assert!(h["gaps"]
                .as_array()
                .unwrap()
                .iter()
                .all(|g| g["first"] != leaf + 1));
        }
    }
}

#[test]
fn a_delivery_inherits_only_the_choices_on_its_result_path() {
    for (file, expected) in [
        ("23/choose_one", &[1, 2][..]),
        ("23/every_arm", &[1, 1, 3, 2][..]),
        ("23/to_caller", &[1, 3, 2, 3][..]),
        ("23/arm_ends", &[1, 2, 2][..]),
        ("23/which_number", &[1, 1, 3, 2, 2][..]),
        ("23/smaller_choice", &[1, 4, 3][..]),
        ("23/afterwards", &[1, 4, 4][..]),
        ("23/tagged", &[2, 2, 2, 2][..]),
    ] {
        let rows = checked(file);
        assert_eq!(rows.len(), expected.len(), "{file}");
        for (r, &n) in rows.iter().zip(expected) {
            assert_eq!(r["decision"], "Inside", "{file}: {}", r["name"]);
            if n == 1 {
                assert!(r["values"]["Ok"].is_object());
                continue;
            }
            let visits = r["values"]["Ok"].as_array().unwrap();
            assert_eq!(visits.len(), n);
            // These two return unit. They deliver a pattern input
            // on just the selected way, with no result supplier.
            if file == "23/tagged" && matches!(r["name"].as_str(), Some("unpack" | "split")) {
                assert_eq!(visits[0]["value"]["events"][3]["target"]["slot"], 1);
                for visit in visits {
                    assert!(visit["value"]["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|e| e["arm_value"].is_null()));
                }
                continue;
            }
            let mut suppliers = std::collections::BTreeSet::new();
            for path in visits {
                let h = &path["value"];
                let mut count = 0;
                for (id, e) in h["events"].as_array().unwrap().iter().enumerate() {
                    let Some(lo) = e["arm_value"]["start"].as_u64() else {
                        continue;
                    };
                    assert!(e["op"] == "Write" || e["op"] == "Return");
                    let hi = e["arm_value"]["end"].as_u64().unwrap();
                    suppliers.insert((lo, hi));
                    assert!(h["turns"].as_array().unwrap().iter().any(|t| {
                        let body = &t["fork"]["arms"][t["arm"].as_u64().unwrap() as usize]["body"];
                        t["start"].as_u64().unwrap() <= id as u64
                            && (id as u64) < t["end"].as_u64().unwrap()
                            && body["start"].as_u64().unwrap() <= lo
                            && hi <= body["end"].as_u64().unwrap()
                    }));
                    count += 1;
                }
                assert!(count > 0);
            }
            // Two literal arms or two mentions of x have different
            // suppliers even when the answer after the join is equal.
            assert!(suppliers.len() >= 2);
        }
    }
}

#[test]
fn only_a_fresh_result_or_the_caller_has_a_direct_delivery() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("destinations.rs");
    std::fs::write(
        &file,
        r#"#![allow(unused)]
fn take(s:String){}
fn call(c:bool,x:String,y:String){take(if c{x}else{y});}
fn previous(c:bool,mut s:String,t:String){s=if c{s}else{t};}
fn unit(c:bool){let z=if c{};}
fn initializer(c:bool,x:String,y:String){let z=if c{x}else{y};take(z);}
fn tail(c:bool,x:String,y:String)->String{match c{true=>x,_=>y}}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "destinations", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("take", "Inside"),
            ("call", "Inside"),
            ("previous", "Inside"),
            ("unit", "Outside"),
            ("initializer", "Inside"),
            ("tail", "Inside"),
        ]
    );
    for (i, delivery) in [(1, "Save"), (2, "Save"), (4, "Write"), (5, "Return")] {
        super::branches::family(&rows[i]);
        for path in rows[i]["values"]["Ok"].as_array().unwrap() {
            let h = &path["value"];
            let end = h["turns"][0]["end"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][end - 1]["op"], delivery);
            if i == 1 {
                let consumer = &h["events"][end];
                assert_eq!(consumer["op"], "Call");
                assert_eq!(consumer["args"], json!([{"From":end-1}]));
            }
        }
    }
}
