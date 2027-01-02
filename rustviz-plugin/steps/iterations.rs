//! Single edits with the same flags as the driver. Each declaration
//! in the batch has its own parameters and one insertion.
use super::*;
mod borrows;
mod continuing;
mod dates;
mod leaving;
mod plain;
mod positions;
mod tested;
use std::collections::{BTreeMap, BTreeSet};

// Each job has its own directory, its own compiler processes and
// no result another one reads. The order of the answers
// is the order of the questions, whichever finishes first.
fn side_by_side<T: Sync, R: Send>(jobs: &[T], ask: impl Fn(&Path, &T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let lanes = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let mut answers: Vec<_> = std::thread::scope(|s| {
        let lanes: Vec<_> = (0..lanes)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = vec![];
                    while let Some((i, job)) = {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        jobs.get(i).map(|job| (i, job))
                    } {
                        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
                        mine.push((i, ask(dir.path(), job)));
                    }
                    mine
                })
            })
            .collect();
        lanes
            .into_iter()
            .flat_map(|lane| lane.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    answers.sort_by_key(|&(i, _)| i);
    assert_eq!(answers.len(), jobs.len());
    answers.into_iter().map(|(_, answer)| answer).collect()
}

// Group by written byte, independently of event numbers on each pass.
// The physical line numbers come from the ordinary editable intervals.
struct Questions<'a> {
    cuts: Vec<Vec<&'a Value>>,
    rows: BTreeMap<usize, (Value, &'a Value)>,
}

fn checked(r: &Value) -> Questions<'_> {
    assert_eq!(
        r["decision"], "Inside",
        "{} {:?}",
        r["name"], r["lowered"]["Err"]
    );
    let values = &r["values"]["Ok"];
    let proof = &r["proof"]["Ok"];
    assert_eq!(
        values["exits"],
        json!([[1], [2, null], [2, null]]),
        "{}",
        r["name"]
    );
    assert_eq!(values["exits"], proof["exits"]);
    let histories = values["words"].as_array().unwrap();
    let proofs = proof["words"].as_array().unwrap();
    assert_eq!((histories.len(), proofs.len()), (5, 5));
    let mut groups = BTreeMap::new();
    let mut physical = BTreeMap::new();
    for (i, (word, proof)) in histories.iter().zip(proofs).enumerate() {
        assert_eq!(word["via"], proof["via"]);
        let h = &word["value"];
        let p = &proof["value"];
        assert!(h.get("shared").is_none());
        // These calls have no reference operands. Each application
        // still has its own (empty) lifetime instantiation.
        let calls = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter_map(|(k, e)| (e["op"] == "Call").then_some(k))
            .collect::<Vec<_>>();
        if calls.is_empty() {
            assert!(p.get("loans").is_none());
        } else {
            let loans = &p["loans"];
            let instances = loans["instances"].as_array().unwrap();
            assert_eq!(
                loans,
                &json!({"issues":{}, "flows":{}, "instances":instances})
            );
            assert_eq!(instances.len(), calls.len());
            for (instance, k) in instances.iter().zip(calls) {
                assert_eq!(instance["call"], k);
                assert_eq!(instance["result"], Value::Null);
                assert_eq!(instance["early"], json!([]));
                assert_eq!(instance["outlives"], json!([]));
                assert_eq!(instance["at"].as_array().unwrap().len(), 2);
            }
        }
        assert_eq!(p["events"], h["events"].as_array().unwrap().len());
        let piece = &h["piece"];
        assert_eq!(piece["back"], i >= 3);
        let n = piece["first"].as_u64().unwrap() as usize;
        if i == 0 {
            assert_eq!(n, 0);
        } else {
            let prefix = &histories[usize::from(i >= 3)]["value"]["events"];
            assert_eq!(
                &h["events"].as_array().unwrap()[..n],
                prefix.as_array().unwrap()
            );
        }
        let cuts = piece["cuts"].as_array().unwrap();
        for cut in cuts {
            let byte = cut["before"].as_u64().unwrap();
            groups.entry(byte).or_insert_with(Vec::new).push(cut);
        }
        let gaps = h["gaps"].as_array().unwrap();
        assert_eq!(p["gaps"], gaps.len());
        assert_eq!(p["answers"], 2 * gaps.len());
        assert_eq!(p["cuts"].as_array().map_or(0, Vec::len), gaps.len());
        for g in gaps {
            let first = g["first"].as_u64().unwrap();
            let last = g["last"].as_u64().unwrap();
            let cut = cuts
                .iter()
                .find(|b| {
                    b["gap"]["cut"] == g["cut"]
                        && if g["inline"].is_number() {
                            b["gap"]["inline"] == g["inline"]
                        } else {
                            b["gap"]["first"].as_u64().unwrap() <= first
                                && last <= b["gap"]["last"].as_u64().unwrap()
                        }
                })
                .unwrap();
            assert_eq!(g["slots"], cut["gap"]["slots"]);
            if g["inline"].is_number() {
                continue;
            }
            for row in first..=last {
                let byte = cut["before"].as_u64().unwrap();
                assert_eq!(*physical.entry(row as usize).or_insert(byte), byte);
            }
        }
    }
    let mut rows = BTreeMap::new();
    let count = groups.len();
    for (index, (&byte, cases)) in groups.iter().enumerate() {
        let phase = if index == 0 {
            json!("Before")
        } else if index + 1 == count {
            json!("After")
        } else {
            json!({"Body":index-1})
        };
        for (&row, &point) in &physical {
            if point == byte {
                rows.insert(row, (phase.clone(), &cases[0]["gap"]["slots"]));
            }
        }
    }
    Questions {
        cuts: groups.into_values().collect(),
        rows,
    }
}

const EXAMPLES: &str = "69/while_examples";

#[test]
fn move_and_refill_have_different_answers() {
    let rows = trace("checked", EXAMPLES);
    for (r, letters) in rows[2..]
        .iter()
        .zip(["yltll", "ttlty", "yry", "yyyy", "yyyyy"])
    {
        let h = checked(r);
        assert_eq!(h.cuts.len(), letters.len());
        for (j, (cases, expect)) in h.cuts.iter().zip(letters.bytes()).enumerate() {
            assert_eq!(cases.len(), if j == 0 { 1 } else { 2 });
            for case in cases {
                let slots = &case["gap"]["slots"];
                assert_eq!(case["failures"], cases[0]["failures"]);
                let (c, s) = (&slots[0], &slots[1]);
                assert_eq!(c["read"], true);
                assert_eq!(c["exclusive"], false);
                assert_eq!(c["assign"], false);
                assert_eq!(c.get("take"), Some(&Value::Null));
                assert_eq!(s["assign"], true);
                assert_eq!(s["read"], expect != b'l');
                assert_eq!(s["exclusive"], expect != b'l');
                assert_eq!(s["take"], expect == b'y');
            }
            let failures = cases[0]["failures"]
                .get("1")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            assert_eq!(failures.is_empty(), expect == b'y');
            for f in failures {
                let later = f["route"].as_array().unwrap().contains(&json!("Back"));
                assert_eq!(f["lost"] == "Edit", expect != b'l');
                assert_eq!(f["needed"] == "Edit", expect != b't');
                if expect == b'r' || (letters == "ttlty" && j == 3) {
                    assert_eq!(f["route"], json!(["Back", "Enter"]));
                    assert_eq!(f["when"], "Again");
                } else if expect == b't' {
                    assert!(!later);
                }
            }
        }
    }
}

#[test]
fn a_loop_brace_can_finish_before_its_semicolon() {
    let rows = trace("checked", "69/line_breaks");
    let h = checked(&rows[2]);
    let gaps: Vec<_> = h
        .rows
        .into_iter()
        .map(|(row, (phase, _))| (row, phase))
        .collect();
    assert_eq!(
        gaps,
        vec![
            (5, json!("Before")),
            (6, json!("Before")),
            (9, json!({"Body":0})),
            (12, json!({"Body":1})),
            (14, json!({"Body":1})),
            (18, json!({"Body":2})),
            (19, json!("After")),
            (20, json!("After")),
            (21, json!("After")),
        ]
    );
    for r in &rows[3..=4] {
        assert!(checked(r).rows.is_empty());
    }
    checked(&rows[6]);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/69/line_breaks.rs");
    let page = output("page", "line breaks", &file);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["drawn"] == true));
}

#[test]
fn a_while_can_have_a_test_statements_and_a_continuation() {
    let rows = trace("membership", "69/other_loops");
    for r in &rows[2..] {
        let expect = match r["name"].as_str().unwrap() {
            "erased_action" | "returned" => "Outside",
            _ => "Inside",
        };
        assert_eq!(r["decision"], expect, "{}", r["name"]);
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/69/other_loops.rs");
    let page = output("page", "a hidden loop", &file);
    for entry in page["inventory"].as_array().unwrap() {
        assert_eq!(
            entry["drawn"],
            entry["decision"] == "Inside",
            "{}",
            entry["name"]
        );
    }
    let last = page["inventory"].as_array().unwrap().last().unwrap();
    assert_eq!(last["name"], "hidden_loop");
    assert_eq!(last["decision"], "Author");
    assert_eq!(last["drawn"], false);
    assert!(page.get("author_warnings").is_none());
}

#[test]
fn the_page_limit_includes_the_loop() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/69/while_examples.rs");
    let send = |n| driver("page", &file, &[], EDITION, Some(n));
    let all = send(4 * 1024 * 1024);
    assert!(all.status.success());
    let limit = all.stdout.len() - 1;
    let one = send(limit);
    assert!(
        one.status.success(),
        "{}",
        String::from_utf8_lossy(&one.stderr)
    );
    assert!(one.stdout.len() <= limit);
    let page: Value = serde_json::from_slice(&one.stdout).unwrap();
    let inventory = page["inventory"].as_array().unwrap();
    assert_eq!(inventory.len(), 7);
    assert!(inventory[..2].iter().all(|e| e["drawn"] == true));
    let omitted: Vec<_> = inventory.iter().filter(|e| e["drawn"] == false).collect();
    assert_eq!(omitted.len(), 1);
    assert_eq!(omitted[0]["dimension"], "page");
    assert_eq!(omitted[0]["notice"], "PageLimit");
    assert_eq!(omitted[0]["limit"], limit);
    assert_eq!(omitted[0]["measured"], all.stdout.len());
}

const HELPERS: &str = "fn make()->String{String::new()}\nfn take(x:String){}\n";

// One rustc invocation per layout. Attribute errors by the primary
// span's enclosing function, never by the number of diagnostics.
fn check_batch(
    dir: &Path,
    source: &str,
    predictions: &BTreeMap<usize, (String, Option<&'static str>)>,
) {
    let mut actual = diagnostics(dir, source, &predictions.keys().copied().collect());
    for (&start, (name, prediction)) in predictions {
        let expected: BTreeSet<_> = prediction.iter().map(|s| s.to_string()).collect();
        let result = actual.remove(&start).unwrap_or_default();
        assert_eq!(
            result, expected,
            "{name}, page says {prediction:?}, compiler says {result:?}"
        );
    }
}

fn diagnostics(
    dir: &Path,
    source: &str,
    starts: &BTreeSet<usize>,
) -> BTreeMap<usize, BTreeSet<String>> {
    let path = dir.join("edits_in_while.rs");
    std::fs::write(&path, source).unwrap();
    let out = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args([
            EDITION,
            "--crate-type=lib",
            "--emit=metadata",
            "-Coverflow-checks=yes",
            "-Zidentify-regions",
            "-Zmir-opt-level=0",
            "-Ztrack-diagnostics=yes",
            "-Zmaximal-hir-to-mir-coverage",
            "--allow",
            "warnings",
            "--error-format=json",
            "--out-dir",
        ])
        .arg(dir)
        .arg(&path)
        .output()
        .unwrap();
    let mut actual = BTreeMap::<usize, BTreeSet<String>>::new();
    let err = String::from_utf8_lossy(&out.stderr);
    for line in err.lines() {
        let d: Value = serde_json::from_str(line).unwrap();
        if d["level"] != "error" || d["code"].is_null() {
            continue;
        }
        let code = d["code"]["code"].as_str().unwrap();
        for span in d["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["is_primary"] == true)
        {
            let byte = span["byte_start"].as_u64().unwrap() as usize;
            let &start = starts.range(..=byte).next_back().unwrap();
            actual.entry(start).or_default().insert(code.into());
        }
    }
    assert_eq!(out.status.success(), actual.is_empty(), "{err}");
    actual
}

#[test]
fn the_compiler_checks_the_same_insertion_in_every_iteration() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let edits = [
        (1, "read", "let k=&s;"),
        (1, "exclusive", "let k=&mut s;"),
        (1, "take", "let k=s;"),
        (1, "assign", "s=make();"),
        (0, "read", "let k=&c;"),
        (0, "exclusive", "let k=&mut c;"),
        (0, "assign", "c=false;"),
        (0, "read", "let k=c;"),
    ];
    for (layout, ending) in ["}\n}", "};\n}", "}\n; }"].into_iter().enumerate() {
        let code = include_str!("69/while_examples.rs").replace("}\n}", ending);
        let path = dir.path().join("original.rs");
        std::fs::write(&path, &code).unwrap();
        let rows = trace_path("checked", "original", &path);
        let mut batch = String::from(HELPERS);
        let mut predictions = BTreeMap::new();
        for r in &rows[2..] {
            let h = checked(r);
            let f = r["name"].as_str().unwrap();
            let last = r["written"]["Ok"]["block"]["end"].as_u64().unwrap() as usize;
            for (row, (_, slots)) in h.rows {
                let start = code.match_indices('\n').nth(row - 2).unwrap().0 + 1;
                for (slot, key, edit) in edits {
                    let allowed = slots[slot][key].as_bool().unwrap();
                    let failure = if allowed {
                        None
                    } else if slot == 1 {
                        Some("E0382")
                    } else if key == "exclusive" {
                        Some("E0596")
                    } else {
                        Some("E0384")
                    };
                    predictions.insert(
                        batch.len(),
                        (format!("{f} above L{row} {edit} layout {layout}"), failure),
                    );
                    let first = r["written"]["Ok"]["block"]["start"].as_u64().unwrap() as usize;
                    batch.push_str(&format!(
                        "fn insert_{}(c:bool,mut s:String) {}{edit}\n{}\n",
                        predictions.len(),
                        &code[first..start],
                        &code[start..last]
                    ));
                }
            }
        }
        assert_eq!(predictions.len(), 176);
        assert_eq!(predictions.values().filter(|p| p.1.is_some()).count(), 61);
        for (name, part) in [
            ("take_only", "take(s);"),
            ("take_twice", "take(s);take(s);"),
        ] {
            predictions.insert(batch.len(), (name.to_string(), Some("E0382")));
            batch.push_str(&format!(
                "fn {name}(c:bool,mut s:String) {{while c {{{part}{ending}\n"
            ));
        }
        check_batch(dir.path(), &batch, &predictions);
    }
}

#[test]
fn a_line_break_between_each_pair_of_tokens() {
    // Annotate completions as we compose the text. Do not infer them
    // from the checker, the syntax tree or the generated picture.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("places_for_a_new_line.rs");
    let mut source = String::from(HELPERS);
    let mut expected = vec![];
    let gap = |point: Value| json!({"Gap":point});
    let p = gap(json!("Before"));
    let z = gap(json!("After"));
    let open = json!("Unfinished");
    let body = |i: usize| gap(json!({"Body":i}));
    let book = "book_waiting_to_be_checked_out";
    let test = "someone_is_waiting_for_a_book";
    for (name, list) in [
        ("empty", ""),
        ("replace", "a"),
        ("replace_twice", "aa"),
        ("lend_and_replace", "ta"),
        ("replace_and_lend", "at"),
    ] {
        let mut words = vec![
            ("{", p.clone()),
            (";", p.clone()),
            ("while", open.clone()),
            (test, open.clone()),
            ("{", body(0)),
            (";", body(0)),
        ];
        for (i, kind) in list.bytes().enumerate() {
            let action: &[&str] = match kind {
                b'a' => &[book, "=", "crate", "::", "make", "(", ")"],
                b't' => &["crate", "::", "take", "(", book, ",", ")"],
                _ => unreachable!(),
            };
            words.extend(action.iter().map(|&word| (word, open.clone())));
            words.extend([(";", body(i + 1)), (";", body(i + 1))]);
        }
        words.extend([("}", z.clone()), (";", z.clone()), (";", z.clone())]);
        for (at, (_, boundary)) in words.iter().enumerate() {
            let title = format!("{name}_line_break_{at}");
            source += &format!("fn {title}({test}: bool, mut {book}: String) ");
            for (i, (word, _)) in words.iter().enumerate() {
                source += word;
                source += if i == at {
                    " /* a /* nested */\n comment */ // here\n\n"
                } else {
                    " "
                };
            }
            source += "}\n";
            expected.push((title, boundary.clone()));
        }
    }
    std::fs::write(&path, source.replace('\n', "\r\n")).unwrap();
    let rows = trace_path("checked", "possible line breaks", &path);
    assert_eq!(rows.len(), expected.len() + 2);
    let mut count = 0;
    for (r, (name, boundary)) in rows[2..].iter().zip(expected) {
        assert_eq!(r["name"], name);
        let h = checked(r);
        // The same byte can be visited several times. Each
        // inline cut is an additional question for both names.
        let inline: BTreeSet<_> = r["values"]["Ok"]["words"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|w| w["value"]["gaps"].as_array().unwrap())
            .filter_map(|g| g["inline"].as_u64())
            .collect();
        count += 2 * inline.len();
        let first = r["written"]["Ok"]["block"]["first"].as_u64().unwrap() as usize;
        let last = r["written"]["Ok"]["block"]["last"].as_u64().unwrap() as usize;
        assert_eq!(last - first, 3, "{name}");
        let wanted = if let Some(at) = boundary.get("Gap") {
            count += 2;
            vec![(first + 2, at.clone()), (first + 3, at.clone())]
        } else {
            vec![]
        };
        let printed = h
            .rows
            .into_iter()
            .map(|(row, (point, _))| (row, point))
            .collect::<Vec<_>>();
        assert_eq!(printed, wanted, "{name}");
    }
    let page = output("page", "possible line breaks", &path);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let svg = page["timeline_panel"].as_str().unwrap();
    // Two consecutive whitespace breaks form one interval per binding.
    assert_eq!(svg.matches("data-rv-kind=\"line\"").count(), count);
    assert!(svg.contains("data-rv-ways"));
}

#[test]
fn read_the_move_and_assignment_on_the_same_line() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/69/while_examples.rs");
    let page = output("page", "the line answers", &path);
    let svg = page["timeline_panel"].as_str().unwrap();
    let doc = roxmltree::Document::parse(svg).unwrap();
    for tag in doc.descendants().filter(|n| n.has_tag_name("text")) {
        assert!(
            matches!(tag.attribute("class"), Some("label" | "fn-sign")),
            "{:?}",
            tag.text()
        );
    }
    let count = |kind| {
        doc.descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some(kind))
            .count()
    };
    for (kind, n) in [
        ("line", 44),
        ("connector", 15),
        ("leave", 10),
        ("back", 10),
        ("summary", 0),
        ("leg", 0),
        ("move", 0),
        ("assign", 0),
    ] {
        assert_eq!(count(kind), n);
    }
    for segment in doc
        .descendants()
        .filter(|m| m.attribute("data-rv-kind") == Some("connector"))
    {
        assert_eq!(segment.attribute("opacity"), Some("0.32"));
        assert!(!segment.attribute("data-tooltip-text").unwrap().is_empty());
    }
    let line = |end: &str| {
        let node = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("line")
                    && m.attribute("data-rv-line-end") == Some(end)
                    && m.attribute("data-rv-label") == Some("s")
            })
            .unwrap();
        node.attribute("data-tooltip-text").unwrap()
    };
    for (end, why) in [
        ("6", "may have moved on L7 in an earlier iteration"),
        ("7", "take(s) on L7 needs it"),
        ("8", "s moved on L7"),
        ("9", "may have moved on L7"),
        ("15", "L13 would move it again in the next iteration"),
        ("20", "the next iteration would move it again"),
    ] {
        assert!(line(end).contains(why), "{}", line(end));
        if matches!(end, "6" | "8" | "9") {
            assert!(line(end).contains("until you assign it a new value."));
        }
    }
    assert_eq!(line("5"), "s owns a String.");
    assert_eq!(svg.matches("data-rv-drop=\"may\"").count(), 2);
    assert!(svg.contains("The old String is dropped here only in the first iteration."));
    assert!(svg.contains("only after zero iterations"));
    assert!(svg.contains("make moves a String into s."));
    assert!(svg.contains("s moves into take."));
    assert_eq!(count("state"), 0);
}

pub(super) fn family(values: &Value, proof: &Value) {
    assert_eq!(values["exits"], proof["exits"]);
    let exits = values["exits"].as_array().unwrap();
    let words = values["words"].as_array().unwrap();
    let proofs = proof["words"].as_array().unwrap();
    assert_eq!(words.len(), proofs.len());
    let mut i = 0;
    let mut reachable = BTreeSet::from([0]);
    for (entry, tree) in exits.iter().enumerate() {
        assert!(reachable.contains(&entry));
        for next in tree.as_array().unwrap() {
            if let Some(to) = next.as_u64() {
                assert!((1..exits.len()).contains(&(to as usize)));
                reachable.insert(to as usize);
            }
            assert_eq!(words[i]["via"], proofs[i]["via"]);
            let h = &words[i]["value"];
            let p = &proofs[i]["value"];
            assert_eq!(p["events"], h["events"].as_array().unwrap().len());
            assert_eq!(p["gaps"], h["gaps"].as_array().unwrap().len());
            assert_eq!(!h["piece"]["to"].is_null(), !next.is_null());
            assert_eq!(!h["piece"]["from"].is_null(), entry != 0);
            assert_eq!(
                p["drops"].as_array().unwrap().len(),
                h["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .skip(h["piece"]["first"].as_u64().unwrap() as usize)
                    .filter(|e| e["op"] == "Drop" || e["op"] == "DropThrough")
                    .count()
            );
            i += 1;
        }
    }
    assert_eq!(i, words.len());
}
