//! An entrance without a last local read and a later conflicting
//! action are distinct events. Read both through the public result.
use super::*;

#[test]
fn one_use_keeps_the_issue_through_the_whole_test() {
    let rows = checked("26/on_skip");
    let r = &rows[0];
    let mut issue = None;
    for k in 0..2 {
        let h = &r["values"]["Ok"][k]["value"];
        let p = &r["proof"]["Ok"][k]["value"]["loans"];
        let x = &gap(h, 5)[1];
        assert_eq!(x["read"], true);
        for key in ["exclusive", "assign", "take"] {
            assert_eq!(x[key], false);
        }
        let keep = &x["demands"][0];
        assert_eq!(keep["by"]["Named"]["slot"], 2);
        let end = &h["shared"]["ends"][0];
        assert_eq!(end["issue"], keep["issue"]);
        assert_eq!(*issue.get_or_insert(end["issue"].clone()), end["issue"]);
        let transition = &p["ends"][0];
        assert_eq!(transition["issue"], end["issue"]);
        assert_ne!(transition["after"], transition["before"]);
        let calls = p["formals"].as_array().unwrap();
        if k == 0 {
            let at = end["after"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][at]["op"], "Complete");
            assert_eq!(end["by"]["Argument"]["call"], h["events"][at]["call"]);
            assert_eq!(end["by"]["Argument"]["call"], calls[0]["call"]);
            assert_eq!(transition["after"], calls[0]["at"]);
            let operand = end["by"]["Argument"]["operand"]
                .as_u64()
                .unwrap()
                .to_string();
            assert_eq!(p["arguments"][&operand], calls[0]["local"]);
            let flows = &p["flows"][calls[0]["local"].as_u64().unwrap().to_string()];
            assert_eq!(flows.as_array().unwrap().len(), 1);
            assert_ne!(
                flows[0].as_array().unwrap().last().unwrap(),
                &calls[0]["region"]
            );
            assert_eq!(calls.len(), 3);
            assert_eq!(gap(h, 6)[1]["exclusive"], false);
            assert_eq!(gap(h, 7)[1]["exclusive"], true);
        } else {
            assert!(end.get("after").is_none() && end.get("by").is_none());
            assert_eq!(end["turn"], 0);
            let name = &end["departed"][0];
            assert_eq!(name["slot"], 2);
            assert_eq!(name["receipt"], keep["by"]["Named"]["receipt"]);
            assert_eq!(name["uses"][0]["first"], 6);
            assert_eq!(calls.len(), 2);
        }
        for s in [1, 2] {
            assert_eq!(gap(h, 8)[s]["read"], true);
        }
        assert_eq!(gap(h, 8)[1]["exclusive"], true);
        assert_eq!(gap(h, 8)[1]["take"], false);
        assert_eq!(gap(h, 9)[1]["exclusive"], true);
        assert_eq!(gap(h, 9)[2]["read"], false);
        assert!(gap(h, 9)[2]["invalid"]["Activation"].is_number());
    }
}

#[test]
fn a_lost_reference_can_still_be_initialized_everywhere() {
    for (file, row, cause) in [
        ("26/left_first", 10, "Move"),
        ("26/changed", 9, "Activation"),
    ] {
        let rows = checked(file);
        let paths = rows[0]["values"]["Ok"].as_array().unwrap();
        for (k, v) in paths.iter().enumerate() {
            let h = &v["value"];
            let g = gap(h, row);
            assert!(g[2]["state"]["Full"].is_number());
            assert_eq!(g[2]["read"], false);
            assert_eq!(g[2]["invalid"][cause].is_number(), k == 0);
            assert_eq!(g[1]["exclusive"], cause == "Activation");
            if k == 1 {
                assert_eq!(gap(h, 8)[2]["read"], true);
            }
        }
    }
}

#[test]
fn last_use_on_one_leg_or_beyond_the_join() {
    let rows = checked("26/same_reader");
    for (i, r) in rows.iter().take(2).enumerate() {
        for (k, v) in r["values"]["Ok"].as_array().unwrap().iter().enumerate() {
            let h = &v["value"];
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends.len(), 1);
            let at = ends[0]["after"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][at]["row"], if i == 0 { 6 + 2 * k } else { 19 });
            assert_eq!(gap(h, 10 + 9 * i as u64)[1]["exclusive"], i == 0);
        }
    }
    let examples = checked("26/supply_limits");
    assert_eq!(
        ledger(&examples),
        [
            ("here", "Inside"),
            ("two", "Inside"),
            ("bridge", "Inside"),
            ("read", "Inside")
        ]
    );
}

#[test]
fn the_fifty_well_typed_choices_have_both_legs() {
    let mut cases = Vec::new();
    let choices = ["", "show(r);", "take(x);", "x.push_str(\"!\");"];
    let mut counts = [0; 4];
    for (z, follow) in choices.iter().enumerate() {
        for (a, left) in choices.iter().enumerate() {
            for b in 0..=4 {
                if z == 1 && (a >= 2 || b == 2 || b == 3) || z >= 2 && (a == 2 || b == 2) {
                    continue;
                }
                let right = if b == 4 {
                    String::new()
                } else {
                    format!("else {{ {} }}", choices[b])
                };
                let body=format!("fn lesson{z}{a}{b}(c:bool, mut x:String) {{\n let r=&x;\n if c {{ {left} }} {right}\n {follow}\n}}\n");
                cases.push(body);
                counts[z] += 1;
            }
        }
    }
    assert_eq!(counts, [20, 6, 12, 12]);
    for (i, set) in cases.chunks(10).enumerate() {
        let src = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("one_ref_{}_{i}.rs", std::process::id()));
        let mut text =
            String::from("#![allow(unused)]\nfn show(s:&String){}\nfn take(s:String){}\n");
        for f in set {
            text.push_str(f);
        }
        std::fs::write(&src, text).unwrap();
        let rows = trace_path("checked", "one reference", &src);
        assert_eq!(rows.len(), set.len() + 2);
        for r in &rows[2..] {
            assert_eq!(r["decision"], "Inside", "{r}");
            branches::family(r);
            assert_eq!(r["proof"]["Ok"].as_array().unwrap().len(), 2);
        }
        let page = output("page", "one reference", &src);
        let ledger = page["inventory"].as_array().unwrap();
        assert_eq!(ledger.len(), rows.len());
        assert!(ledger.iter().all(|e| e["drawn"] == true));
    }
}
