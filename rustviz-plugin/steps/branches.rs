//! Public evidence. Use the committed source, the real 2024 compiler
//! and three independently produced sequences of keys.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

// Read the serialized source list. Every optional comparison
// contributes two distinct paths to its continuation.
fn preparations<'a>(tree: &'a Value, test: &Value) -> Option<&'a [Value]> {
    if tree
        .get("Choose")
        .is_some_and(|c| c["test"]["site"] == *test)
    {
        return tree["Choose"]["arms"].as_array().map(Vec::as_slice);
    }
    match tree {
        Value::Object(m) => m.values().find_map(|v| preparations(v, test)),
        Value::Array(a) => a.iter().find_map(|v| preparations(v, test)),
        _ => None,
    }
}

fn comparison_trials(r: &Value, t: &Value) -> Vec<(usize, Value, Vec<Value>)> {
    let alternatives = preparations(&r["written"]["Ok"], &t["fork"]["test"]).unwrap();
    assert_eq!(
        alternatives.len(),
        t["fork"]["arms"].as_array().unwrap().len()
    );
    let mut out = vec![];
    for (arm, a) in alternatives.iter().enumerate() {
        assert_eq!(a["label"], t["fork"]["arms"][arm]["label"]);
        let candidates = a["candidates"].as_array().unwrap();
        for (j, c) in candidates.iter().enumerate() {
            let member = if candidates.len() == 1 {
                Value::Null
            } else {
                json!(j)
            };
            let mut incoming = vec![vec![]];
            for part in c["checks"].as_array().unwrap() {
                let mut next = vec![];
                for mut path in incoming {
                    if part["optional"].as_bool().unwrap() {
                        next.push(path.clone());
                    }
                    path.push(part["test"].clone());
                    next.push(path);
                }
                assert!(next.len() <= 64);
                incoming = next;
            }
            out.extend(incoming.into_iter().map(|p| (arm, member.clone(), p)));
        }
    }
    out
}

pub(super) fn family(r: &Value) {
    let histories = r["values"]["Ok"].as_array().unwrap();
    let proofs = r["proof"]["Ok"].as_array().unwrap();
    let routes = r["lowered"]["Ok"]["normal"].as_array().unwrap();
    assert_eq!(routes.len(), histories.len());
    assert_eq!(routes.len(), proofs.len());
    assert!((2..=64).contains(&histories.len()));
    let mut leaves = BTreeSet::new();
    let mut internal = BTreeMap::new();
    let mut answers = BTreeMap::new();
    for ((path, result), route) in histories.iter().zip(proofs).zip(routes) {
        assert_eq!(path["via"], route["via"]);
        assert_eq!(path["via"], result["via"]);
        let h = &path["value"];
        let p = &result["value"];
        let events = h["events"].as_array().unwrap();
        let gaps = h["gaps"].as_array().unwrap();
        assert_eq!(p["events"], events.len());
        assert_eq!(p["gaps"], gaps.len());
        assert_eq!(p["cuts"].as_array().map_or(0, Vec::len), gaps.len());
        assert_eq!(
            p["drops"].as_array().unwrap().len(),
            events
                .iter()
                .filter(|e| e["op"] == "Drop" || e["op"] == "DropThrough")
                .count()
        );
        let turns = h["turns"].as_array().unwrap();
        let key = path["via"].as_array().unwrap();
        assert_eq!(key.len(), turns.len());
        let mut prefix = vec![];
        for (edge, t) in key.iter().zip(turns) {
            assert_eq!(edge["test"], t["fork"]["test"]);
            let arms = t["fork"]["arms"].as_array().unwrap();
            let arity = if t["trial"].is_null() {
                assert_eq!(edge["arm"], t["arm"]);
                arms.len()
            } else {
                let options = comparison_trials(r, t);
                let (arm, member, tests) = &options[edge["arm"].as_u64().unwrap() as usize];
                assert_eq!(edge, &t["trial"]["choice"]);
                assert_eq!(t["arm"], *arm);
                assert_eq!(&t["trial"]["member"], member);
                assert_eq!(t["trial"]["tests"].as_array().unwrap(), tests);
                options.len()
            };
            assert_eq!(edge["arity"], arity);
            let info = (edge["test"]["start"].as_u64().unwrap(), arity);
            assert_eq!(*internal.entry(prefix.clone()).or_insert(info), info);
            let index = edge["arm"].as_u64().unwrap() as usize;
            assert!(index < arity);
            prefix.push(index);
            let start = t["start"].as_u64().unwrap();
            let end = t["end"].as_u64().unwrap();
            assert!(start <= end && end <= events.len() as u64);
        }
        assert!(leaves.insert(prefix));
        for g in gaps {
            for (i, a) in g["slots"].as_array().unwrap().iter().enumerate() {
                let s = g["active"][i].as_u64().unwrap_or(i as u64);
                let key = (g["first"].as_u64().unwrap(), g["inline"].as_u64(), s);
                let permission = [
                    &a["read"],
                    &a["exclusive"],
                    &a["take"],
                    &a["assign"],
                    &a["through"],
                ];
                assert_eq!(*answers.entry(key).or_insert(permission), permission);
            }
        }
    }
    for (prefix, &(_, n)) in &internal {
        assert!(!leaves.contains(prefix));
        for arm in 0..n {
            let mut child = prefix.clone();
            child.push(arm);
            assert!(leaves.contains(&child) || internal.contains_key(&child));
        }
    }
}

#[test]
fn branches_have_a_complete_checked_ledger_and_a_finite_limit() {
    for file in [
        "21/braces",
        "21/parallel_calls",
        "21/positions",
        "21/causes",
        "21/perhaps",
        "21/refill",
        "21/tests",
        "21/inside",
        "21/successive",
    ] {
        assert!(checked(file).iter().all(|r| r["decision"] == "Inside"));
    }
    let controls = checked("21/limits");
    assert_eq!(
        ledger(&controls),
        [
            ("before", "Inside"),
            ("many", "TooLarge"),
            ("looping", "Outside"),
            ("after", "Inside")
        ]
    );
    assert_eq!(controls[1]["dimension"], "ways");
    assert_eq!(controls[1]["limit"], 64);
    let src = format!("fn six(c:bool){{ {} }}", "if c {}\n".repeat(6));
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("sixty_four.rs");
    std::fs::write(&file, src).unwrap();
    let row = &trace_path("checked", "six", &file)[0];
    family(row);
    assert_eq!(row["values"]["Ok"].as_array().unwrap().len(), 64);
    let diagram = output("page", "six", &file);
    assert_eq!(diagram["inventory"][0]["drawn"], true);
    assert!(diagram["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("data-rv-ways=\"ffffffffffffffff\""));
}

#[test]
fn previous_moves_and_new_receipts_are_correlated_on_every_way() {
    let rows = checked("21/successive");
    let paths = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 8);
    for (ordinal, path) in paths.iter().enumerate() {
        let h = &path["value"];
        let [first, second, third] = [4, 2, 1].map(|k| ordinal & k == 0);
        let mut end = vec![];
        if !third {
            end.push(3);
        }
        if !second {
            end.push(2);
        }
        if !first || second || third {
            end.push(1);
        }
        let got = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["cause"]["Exit"].as_u64())
            .collect::<Vec<_>>();
        assert_eq!(got, end);
        let s = &gap(h, 8)[1];
        assert_eq!(s["read"], false);
        assert_eq!(s["assign"], true);
        if let Some(id) = s["state"]["Full"].as_u64() {
            let receipt = &h["events"][id as usize];
            assert_eq!(
                receipt["row"],
                if third {
                    7
                } else if second {
                    6
                } else {
                    4
                }
            );
        } else {
            assert_eq!(ordinal, 3);
            assert_eq!(
                h["events"][s["state"]["Moved"].as_u64().unwrap() as usize]["row"],
                5
            );
        }
    }
}

#[test]
fn whole_edits_probe_joined_answers_and_their_continuations() {
    let file = "21/refill";
    let rows = checked(file);
    let original = include_str!("21/refill.rs");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let source = dir.path().join("edit.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut seen = BTreeSet::new();
    for (function, slot, lines) in [
        (1, 2, vec![6, 7, 8, 9]),
        (2, 3, vec![14, 16, 19]),
        (3, 1, vec![23, 25, 26, 27, 28]),
    ] {
        for line in lines {
            for h in rows[function]["values"]["Ok"].as_array().unwrap() {
                let Some(g) = h["value"]["gaps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|g| g["first"] == line)
                else {
                    continue;
                };
                let answer = &g["slots"][slot];
                for (key, edit) in [
                    ("read", "; let _ = &s;"),
                    ("exclusive", "; let _ = &mut s;"),
                    ("take", "; take(s);"),
                    ("assign", "; s = String::new();"),
                ] {
                    if !seen.insert((line, key)) {
                        continue;
                    }
                    let mut src = original.lines().collect::<Vec<_>>();
                    src.insert(line - 1, edit);
                    std::fs::write(&source, src.join("\n")).unwrap();
                    let trial = Command::new(&rustc)
                        .args([
                            EDITION,
                            "--crate-type=lib",
                            "--emit=metadata",
                            "--color=never",
                            "--out-dir",
                        ])
                        .arg(dir.path())
                        .arg(&source)
                        .output()
                        .unwrap();
                    let err = String::from_utf8_lossy(&trial.stderr);
                    if !trial.status.success() {
                        assert!(
                            ["E0381", "E0382", "E0384", "E0596"]
                                .iter()
                                .any(|n| err.contains(n)),
                            "L{line} {edit} {err}"
                        );
                    }
                    assert_eq!(
                        trial.status.success(),
                        answer[key].as_bool().unwrap(),
                        "L{line} {edit} {err}"
                    );
                }
            }
        }
    }
    assert_eq!(seen.len(), 48);
}

#[test]
fn the_return_edge_of_a_tail_call_is_still_in_the_arm() {
    let rows = checked("21/frontiers");
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let row = &rows[2];
    let at = |arm: usize, line: u64| {
        let i = row["values"]["Ok"][arm]["value"]["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .position(|g| g["first"] == line)
            .unwrap();
        &row["proof"]["Ok"][arm]["value"]["cuts"][i]
    };
    let edge = &at(0, 8)["Edge"];
    assert!(edge["from"].is_number());
    assert_eq!(edge["to"], at(0, 11)["Before"]["block"]);
    assert_eq!(at(0, 11), at(1, 11));
    assert_ne!(at(1, 10), at(1, 11));
}

#[test]
fn successive_forks_reuse_paper_but_add_work() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("size.rs");
    let arms = |n| format!("{}if c {{}}", "if c {} else\n".repeat(n));
    let src = format!(
        "fn eight(c:bool){{\n{}\n}}\nfn nine(c:bool){{\n{}\n}}\nfn costly(c:bool){{\n{}{}\n}}\nfn after(){{}}",
        arms(6), arms(7), "if c {}\n".repeat(6),
        (0..160).map(|i|format!("let x{i}: i32;\n")).collect::<String>()
    );
    std::fs::write(&file, src).unwrap();
    let rows = trace_path("checked", "limits", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("eight", "Inside"),
            ("nine", "TooLarge"),
            ("costly", "TooLarge"),
            ("after", "Inside")
        ]
    );
    assert_eq!(rows[1]["dimension"], "lanes");
    assert_eq!(rows[1]["measured"], 9);
    assert_eq!(rows[2]["dimension"], "grid");
    assert!(rows[2]["lowered"]["Err"]["reason"]["Budget"].is_object());
    let page = output("page", "limits", &file);
    for (i, entry) in page["inventory"].as_array().unwrap().iter().enumerate() {
        assert_eq!(entry["drawn"], i == 0 || i == 3);
    }
}

#[test]
fn a_detached_semicolon_after_a_unit_block_leaves_a_place_to_write() {
    let rows = checked("21/positions");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let source = dir.path().join("semicolon.rs");
    for (function, line) in [(4, 27), (5, 36)] {
        for path in rows[function]["values"]["Ok"].as_array().unwrap() {
            let slots = gap(&path["value"], line);
            let x = slots.as_array().unwrap().last().unwrap();
            assert_eq!(x["read"], false);
            assert_eq!(x["assign"], true);
        }
        // The edit really uses the existing semicolon as its own.
        for (edit, expected) in [("&x", false), ("x = String::new()", true)] {
            let mut lines = include_str!("21/positions.rs").lines().collect::<Vec<_>>();
            lines.insert(line as usize - 1, edit);
            std::fs::write(&source, lines.join("\n")).unwrap();
            let result = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
                .args([EDITION, "--crate-type=lib", "--emit=metadata", "--out-dir"])
                .arg(dir.path())
                .arg(&source)
                .output()
                .unwrap();
            let diagnostics = String::from_utf8_lossy(&result.stderr);
            assert_eq!(
                result.status.success(),
                expected,
                "{edit} at {line} {diagnostics}"
            );
            assert!(expected || diagnostics.contains("E0382"), "{diagnostics}");
        }
    }
    let grouped = &checked("21/braces")[5];
    for path in grouped["values"]["Ok"].as_array().unwrap() {
        assert!(path["value"]["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["last"].as_u64().unwrap() < 36 || g["first"].as_u64().unwrap() > 36));
    }
}

#[test]
fn a_test_and_its_arms_use_the_same_receiver_rule() {
    for file in ["57/receiving", "57/terminal", "57/first_operand"] {
        for row in checked(file) {
            assert_eq!(row["decision"], "Inside", "{}", row["name"]);
        }
        let p = page::draw(file);
        for entry in p["inventory"].as_array().unwrap() {
            assert_eq!(entry["drawn"], true, "{}", entry["name"]);
        }
    }
    let rows = checked("57/receiving");
    for way in rows[1]["values"]["Ok"].as_array().unwrap() {
        let h = &way["value"];
        assert_eq!(gap(h, 13)[0]["exclusive"], false);
        assert_eq!(gap(h, 19)[0]["exclusive"], true);
        assert_eq!(gap(h, 19)[2]["read"], false);
        let last = &h["shared"]["ends"][0];
        let event = |n: &Value| &h["events"][n.as_u64().unwrap() as usize];
        assert_eq!(event(&last["issue"])["row"], 12);
        assert_eq!(event(&last["by"]["Argument"]["operand"])["mode"], "Share");
        assert_eq!(
            event(&last["after"])["call"],
            last["by"]["Argument"]["call"]
        );
    }
}

#[test]
fn even_shared_references_can_have_many_predecessors() {
    use std::fmt::Write;
    // Oppositely ordered copies give all names the same ancestors
    // without a single mutable reference. Count before path expansion.
    let mut src = String::from("fn before(){}\nfn all(c:bool, a:i32, b:i32){\n");
    for i in 0..64 {
        writeln!(src, "let p{i}:&i32;").unwrap();
    }
    src.push_str("if c {\np0=&a;\n");
    for i in 1..64 {
        writeln!(src, "p{i}=p{};", i - 1).unwrap();
    }
    src.push_str("} else {\np63=&b;\n");
    for i in (0..63).rev() {
        writeln!(src, "p{i}=p{};", i + 1).unwrap();
    }
    src.push_str("}\n}\nfn after(){}\n");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("chains.rs");
    std::fs::write(&path, src).unwrap();
    let records = trace_path("checked", "chains", &path);
    assert_eq!(
        ledger(&records),
        [
            ("before", "Inside"),
            ("all", "TooLarge"),
            ("after", "Inside")
        ]
    );
    let limit = &records[1];
    assert_eq!(limit["dimension"], "ancestry");
    assert_eq!(limit["limit"], 1_200_000);
    assert!(limit["measured"].as_u64().unwrap() > 1_200_000);
    assert!(limit.get("values").is_none());
    let diagram = output("page", "chains", &path);
    let inventory = diagram["inventory"].as_array().unwrap();
    assert_eq!(
        inventory
            .iter()
            .map(|e| e["drawn"].as_bool().unwrap())
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    assert_ne!(inventory[1]["notice"], "Unchecked");
}

#[test]
fn the_move_precedes_both_branches_and_only_one_replacement() {
    let rows = checked("71/after_a_move");
    let paths = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for path in paths {
        let h = &path["value"];
        let events = h["events"].as_array().unwrap();
        let i = events
            .iter()
            .position(|e| e["row"] == 7 && e["mode"] == "Move")
            .unwrap();
        let replaced = h["turns"][0]["arm"] == 0;
        let s = &gap(h, 11)[2];
        assert_eq!(s["read"], false);
        assert_eq!(s["assign"], true);
        if replaced {
            assert_eq!(
                events[s["state"]["Full"].as_u64().unwrap() as usize]["row"],
                9
            );
        } else {
            assert_eq!(s["state"]["Moved"], i);
        }
        assert_eq!(events.iter().any(|e| e["cause"]["Exit"] == 2), replaced);
    }
}
