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

#[test]
fn printing_keeps_the_number_but_releases_its_inputs() {
    let rows = checked("everyday/measure");
    assert_eq!(
        ledger(&rows),
        [
            ("letters", "Inside"),
            ("again", "Inside"),
            ("waiting", "Inside"),
            ("together", "Inside"),
        ]
    );
    for (r, number) in rows.iter().zip([1, 2, 1, 2]) {
        let p = &r["proof"]["Ok"]["loans"]["formatting"][0];
        let h = &r["values"]["Ok"];
        let e = &h["events"];
        let call = p["call"].as_u64().unwrap() as usize;
        let private = p["scalars"].as_object().unwrap();
        assert_eq!(private.len(), number);
        assert_eq!(e[call - 1]["op"], "Complete");
        let fields = e[call]["args"].as_array().unwrap();
        for (k, issue) in private {
            assert!(fields.contains(&json!({"From":k.parse::<usize>().unwrap()})));
            let producer = &e[k.parse::<usize>().unwrap()];
            assert_eq!(producer["op"], "Call");
            assert_ne!(issue["index"], p["array"]["index"]);
            assert!(h["shared"]["loans"].get(k).is_none());
        }
    }
    let h = &rows[1]["values"]["Ok"];
    let ends = h["shared"]["ends"].as_array().unwrap();
    let old = ends.iter().find(|e| e["issue"] == 1).unwrap();
    assert_eq!(
        ops(h)[old["after"].as_u64().unwrap() as usize],
        ("Complete", 11)
    );
    // The print holds view and its referent while the fallback
    // executes. The borrow for pop has ended.
    let h = &rows[2]["values"]["Ok"];
    for row in [22, 23] {
        let at = gap(h, row);
        assert_eq!(at[0]["exclusive"], false);
        assert_eq!(at[1]["exclusive"], true);
        for s in [0, 2] {
            let demands = at[s]["demands"].as_array().unwrap();
            assert_eq!(demands.len(), 1);
            let held = &demands[0]["by"]["Argument"];
            assert_eq!(
                ops(h)[held["operand"].as_u64().unwrap() as usize],
                ("Borrow", 20)
            );
            assert_eq!(
                ops(h)[held["call"].as_u64().unwrap() as usize - 1],
                ("Complete", 25)
            );
        }
    }
    assert_eq!(gap(h, 26)[0]["exclusive"], true);
}

#[test]
fn one_private_result_can_feed_multiple_formatters() {
    let rows = checked("everyday/printing_calls");
    assert_eq!(rows.len(), 9);
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let label = &rows[1];
    let proof = &label["proof"]["Ok"]["loans"]["formatting"][0];
    assert_eq!(proof["scalars"].as_object().unwrap().len(), 2);
    let events = label["values"]["Ok"]["events"].as_array().unwrap();
    let call = &events[proof["call"].as_u64().unwrap() as usize];
    assert_eq!(call["args"].as_array().unwrap().len(), 3);
    assert_eq!(call["format"]["records"].as_array().unwrap().len(), 4);
    assert_eq!(
        events
            .iter()
            .filter(|e| e["definition"]
                .as_str()
                .is_some_and(|s| s.ends_with("::len")))
            .count(),
        1
    );
}

#[test]
fn the_boundary_is_the_producer_and_the_result_type() {
    let rows = checked("everyday/print_limits");
    assert_eq!(
        ledger(&rows),
        [
            ("direct", "Inside"),
            ("owned", "Inside"),
            ("reference", "Inside"),
            ("whole", "Inside"),
            ("calculation", "Inside"),
            ("indirect", "Outside"),
            ("forward", "Inside"),
            ("changed", "Inside"),
            ("last", "Inside"),
            ("nested", "Inside"),
        ]
    );
    // The first number is in the printer's own place before
    // the block in the second call assigns to n.
    let h = &rows[7]["values"]["Ok"];
    let events = h["events"].as_array().unwrap();
    let reads = events
        .iter()
        .filter(|e| e["op"] == "Read")
        .collect::<Vec<_>>();
    let calls = events
        .iter()
        .enumerate()
        .filter(|(_, e)| e["op"] == "Call")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let write = events.iter().position(|e| e["op"] == "Write").unwrap();
    assert_eq!(calls.len(), 3);
    assert!(calls[0] < write && write < calls[1] && calls[1] < calls[2]);
    assert_eq!(
        events[calls[2]]["args"],
        json!([{"From":calls[0]}, {"From":calls[1]}])
    );
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0]["receipt"], 0);
    assert_eq!(reads[1]["receipt"], write);
    assert_eq!(gap(h, 31)[0]["assign"], true);
}

#[test]
fn a_format_scope_can_hold_storage_longer_than_the_loan() {
    let rows = checked("everyday/printing_calls");
    let h = &rows[8]["values"]["Ok"];
    let proof = &rows[8]["proof"]["Ok"]["loans"];
    let e = ops(h);
    let ends = h["shared"]["ends"].as_array().unwrap();
    let (id, private) = h["shared"]["forwarded"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, f)| f[0]["kind"] == "Shared")
        .unwrap();
    let id = id.parse::<usize>().unwrap();
    assert_eq!(e[id], ("Borrow", 46));
    let end = ends.iter().find(|t| t["issue"] == id).unwrap()["after"]
        .as_u64()
        .unwrap();
    assert_eq!(e[end as usize], ("Complete", 46));
    assert_eq!(private[0]["storage"]["last"], 51);
    assert_eq!(
        proof["formatting"][0]["scalars"].as_object().unwrap().len(),
        2
    );
    for line in [48, 49] {
        let before = gap(h, line);
        assert_eq!(before[1]["read"], false);
        assert_eq!(before[3]["through"]["write"], false);
    }
    assert_eq!(gap(h, 52)[3]["through"]["write"], true);
}

#[test]
fn formatted_results_count_on_the_rows_that_produce_them() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("charges.rs");
    let mut text = String::from("fn id(x:i32)->i32{x}\n");
    for (name, count, sep) in [
        ("full", 5, ", "),
        ("too_many", 6, ", "),
        ("spread", 17, ",\n    "),
    ] {
        let spec = vec!["{}"; count].join(" ");
        let args = vec!["id(x)"; count].join(sep);
        text.push_str(&format!(
            "fn {name}(x:i32) {{\n    println!(\"{spec}\", {args});\n}}\n"
        ));
    }
    std::fs::write(&path, text).unwrap();
    let rows = trace_path("checked", "charges", &path);
    assert_eq!(rows[1]["written"]["Ok"]["busiest"], json!([3, 16]));
    assert_eq!(rows[2]["written"]["Ok"]["busiest"], json!([6, 19]));
    assert_eq!(rows[3]["written"]["Ok"]["busiest"], json!([9, 4]));
    let page = output("page", "charges", &path);
    let functions = &page["inventory"];
    assert_eq!(functions[1]["drawn"], true);
    assert_eq!(functions[2]["notice"], "Crowded");
    assert_eq!(functions[3]["drawn"], true);
}
