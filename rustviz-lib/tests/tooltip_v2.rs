//! V2 pins run against the installed binaries, in fresh scratch crates.
//! Only child processes opt in. V1 wording tests keep their environment.
#[path = "../../rustviz-plugin/src/text_oracle/v2/replay.rs"]
mod replay;

use roxmltree::Document;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

fn render(dir: &Path, fixture: &str) -> (String, Vec<Value>) {
    let (svg, side) = render_with_census(dir, fixture, false);
    (svg, side["records"].as_array().unwrap().clone())
}
fn render_with_census(dir: &Path, fixture: &str, census: bool) -> (String, Value) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests");
    let book = fixtures.join("book");
    fs::create_dir_all(dir.join("src")).unwrap();
    let filename = format!("{fixture}.rs");
    let path = if book.join(&filename).is_file() {
        book.join(&filename)
    } else {
        fixtures.join(&filename)
    };
    fs::copy(path, dir.join("src/lib.rs")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='example'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(
        dir.join("rust-toolchain.toml"),
        include_str!("../../rust-toolchain.toml"),
    )
    .unwrap();
    let log = dir.join("proofs.json");
    if log.exists() {
        fs::remove_file(&log).unwrap();
    }
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin")
        .current_dir(dir)
        .env("RV3_TOOLTIP_V2", "1")
        .env("RV3_TOOLTIP_LOG", &log)
        .env_remove("RV3_FACTS")
        .env_remove("RV3_CONTRACT");
    if census {
        cmd.env("RV3_CONTRACT", "1");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{fixture} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let panels: Value = serde_json::from_slice(&out.stdout).unwrap();
    let svg = panels["timeline_panel"].as_str().unwrap();
    assert!(
        svg.contains("data-tooltip-brief="),
        "{fixture} has no Brief tooltip"
    );
    let side: Value = serde_json::from_slice(&fs::read(log).unwrap()).unwrap();
    assert_eq!(side["errors"], json!([]));
    (svg.into(), side)
}

fn check(fixture: &str, expect: &[(&str, &str, &str)], reject: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    for &(mark, explain, brief) in expect {
        assert!(
            doc.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|s| s.starts_with(mark))
                && n.attribute(replay::TEXT)
                    .is_some_and(|s| s.contains(explain))
                && n.attribute(replay::BRIEF)
                    .is_some_and(|s| s.contains(brief))),
            "{fixture} {mark} missing {explain} / {brief}"
        );
    }
    for text in reject {
        assert!(!svg.contains(text), "{fixture} must not say {text}");
    }
}

#[test]
fn field_move_and_remaining_access() {
    // _3 = move (_1.0: String). Reading p.age compiles, using all
    // of p after this statement gives E0382.
    check(
        "c4_14_partial_move_field",
        &[
            (
                "String::from>p.name@",
                "p.name receives the value returned by String::from.",
                "Store String::from’s result in p.name.",
            ),
            ("p.name>n@", "p.name moves to n.", "Move p.name to n."),
            ("p@L8-9:line", "p.name is uninitialized", "p.age readable"),
        ],
        &["p moves to n.", "Move p to n."],
    );
}
#[test]
fn different_incoming_edges() {
    // Only the successful downcast moves ((_1 as Some).0: String).
    // The other arm reaches the join with the whole value initialized.
    check(
        "c6_07_if_let_else_string",
        &[
            (
                "name>n@",
                "Some payload of name moves to n.",
                "Some payload of name to n.",
            ),
            (
                "name@L7:dot:branch_join",
                "only some incoming paths",
                "isn’t initialized on every path",
            ),
        ],
        &[
            "\"name moves to n.",
            "On this path, name moves to n.",
            "Move name to n.",
            "On this path, move name to n.",
        ],
    );
}
#[test]
fn distinct_last_reads_and_return_edges() {
    // _2 = &_1 and _3 = &_1. Formatting separately borrows _2 and
    // _3; the two original regions include the _print terminator.
    check(
        "c4_06_nll_shared_then_mut",
        &[
            (
                "r1@L5:dot",
                "last direct use of the reference in r1",
                "Last direct use of r1.",
            ),
            (
                "r2@L5:dot",
                "last direct use of the reference in r2",
                "Last direct use of r2.",
            ),
            (
                "s@L5:dot",
                "created for r1 ends when the call in println! returns",
                "created for r2 on return in println!",
            ),
            (
                "s>r3@",
                "r3 receives a mutable reference to s.",
                "Borrow s for r3 (mutable).",
            ),
            (
                "r3@L7:dot",
                "Rust reserves a mutable borrow of *r3",
                "Activate mutable borrow of *r3.",
            ),
        ],
        &[
            "r1 receives a mutable reference",
            "r2 receives a mutable reference",
        ],
    );
}
#[test]
fn ties_are_not_referent_predictions() {
    // fn longest<'a>(&'a str, &'a str) -> &'a str. Neither formal
    // uniquely determines the returned reference.
    check(
        "c10_07_longest_inner_scope",
        &[
            (
                "result@L9:dot",
                "both parameters (from string1 and string2) share a lifetime",
                "both inputs (from string1 and string2) to its result",
            ),
            (
                "result@L9:dot",
                "keeps string1 and string2 borrowed through the last direct use of result",
                "Keep string1 and string2 borrowed",
            ),
        ],
        &["result refers to string1", "result refers to string2"],
    );
}
#[test]
fn scratch_move_does_not_change_source_mode() {
    // _3 = copy _1 followed by add_one(move _3).
    check(
        "c4_15_mutate_copy_int",
        &[(
            "a>add_one@",
            "a is copied to parameter 1 of add_one.",
            "Copy a to parameter 1 of add_one.",
        )],
        &["a moves to parameter", "Move a to parameter"],
    );
}
#[test]
fn staged_noncopy_argument() {
    // _3 = move _1 followed by takes(move _3).
    check(
        "c4_12_move_then_reassign",
        &[(
            "s@b4_p1>takes@",
            "s moves to parameter 1 of takes.",
            "Move s to parameter 1 of takes.",
        )],
        &["Copy s to parameter"],
    );
}
#[test]
fn closure_aggregate_is_not_an_invocation() {
    // _2 = {closure...} { s: move _1 }; _4 = move _2; call_once(move _4, ...).
    check(
        "c13_02_fnonce_move_return",
        &[
            (
                "f>f@",
                "f moves to the closure call.",
                "Move f to the closure call.",
            ),
            (
                "f>t@",
                "t receives the value returned by f.",
                "Store f’s result in t.",
            ),
            (
                "s>f@",
                "s moves to the closure in f.",
                "Move s to the closure in f.",
            ),
        ],
        &["s moves to parameter 1 of call_once"],
    );
}
#[test]
fn write_is_to_the_projected_place() {
    // (*_1).0 = const 0_u32, _1: &mut Counter
    check(
        "x02_mut_self_field_assign_plain",
        &[(
            "self@L7:dot",
            "writes a new value to (*self).n.",
            "Write to (*self).n.",
        )],
        &["Write to self.", "Write to *self."],
    );
}

#[test]
fn shared_reference_in_a_mutable_slot() {
    // *mut_of_shared = &b. This changes the stored reference and
    // gives no write permission to the underlying String.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "fubatch1_rt38_shared_of_mut_vs_mut_of_shared");
    let writes: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "WriteThrough")
        .collect();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0]["fact"]["dest"]["ty"], "SharedRef");
    assert!(svg.contains("writes a new shared reference to *mut_of_shared."));
    assert!(!svg.contains("mutable reference to *mut_of_shared"));
}

#[test]
fn signature_for_library_receiver_and_lifetime_parameterized_result() {
    // String::as_str(&self) -> &str, followed by _2 = &(*_3).
    check(
        "c8_16_as_str",
        &[
            (
                "as_str>t@",
                "t gets a shared reference by reborrowing as_str’s result.",
                "Reborrow as_str’s result for t.",
            ),
            (
                "t@L3:dot",
                "the receiver (from s) shares a lifetime",
                "as_str ties the receiver (from s)",
            ),
        ],
        &["t now holds a mutable reference"],
    );
    // mk(&mut String) -> H<'_>. The lifetime argument belongs to
    // the returned struct. downgrade(&mut String) -> &str is shared.
    check(
        "shared_ref_holding_mut_loan_1122",
        &[
            (
                "hf@L55:dot",
                "In mk’s signature, parameter 1 (from f) shares a lifetime",
                "parameter 1 (from f)",
            ),
            (
                "ra@L15:dot",
                "ra now holds a shared reference.",
                "Store a shared reference in ra.",
            ),
        ],
        &["ra now holds a mutable reference"],
    );
}

#[test]
fn copied_holder_last_use_does_not_release_the_loan() {
    // _3 = copy _2 and a later branch reads _3. _2 is dead after
    // the copy, but the region borrowed from _1 extends into that arm.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "copied_ref_end_in_arm_then_fn_1532");
    let copy = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Copy" && r["fact"]["source"]["name"] == "a")
        .unwrap();
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "LastUse"
        && r["fact"]["holder"]["name"] == "a"
        && r["witness"] == copy["witness"]));
    assert!(!rows
        .iter()
        .any(|r| r["fact"]["kind"] == "End" && r["mark"].as_str().unwrap().contains("@L4:")));
}

#[test]
fn outlives_is_not_equality() {
    // shorten<'a,'b>(x:&'a str,_y:&'b str)->&'b str where 'a:'b.
    // In pick the equality is instead with the first argument.
    check(
        "outlives_bound_1125",
        &[
            (
                "r1@L8:dot",
                "parameter 2 (from t1) shares a lifetime",
                "shorten ties parameter 2",
            ),
            (
                "r2@L13:dot",
                "parameter 1 (from s2) shares a lifetime",
                "pick ties parameter 1",
            ),
            (
                "p4@L25:dot",
                "parameter 2 (from t4) shares a lifetime",
                "part ties parameter 2",
            ),
        ],
        &[
            "shorten ties parameter 1",
            "pick ties parameter 2",
            "part ties parameter 1",
        ],
    );
}

#[test]
fn shared_reborrow_and_constant_index() {
    // _7 = copy _3[0 of 2], _10 = &(*_7), _9 = read(move _10).
    check(
        "aggregate_hold_end_1941",
        &[
            (
                "items@b4_p0>first@",
                "shared reference in items[0] is copied to first.",
                "Copy items[0] to first.",
            ),
            (
                "first@L10:call",
                "Parameter 1 of read receives a shared reference to *first.",
                "Borrow *first for Parameter 1 of read",
            ),
        ],
        &["items[1] is copied to first.", "mutable borrow of *first"],
    );
}

#[test]
fn flagged_and_unconditional_drops() {
    // In ElaborateDrops, switchInt(copy _18) gates drop(_1), and
    // switchInt(copy _17) gates drop(_5).
    check(
        "collection_drop_holds_flag",
        &[
            (
                "words@L12:dot",
                "checks a drop flag and drops words",
                "Drop words if initialized.",
            ),
            (
                "maybe@L12:dot",
                "checks a drop flag and drops maybe",
                "Drop maybe if initialized.",
            ),
        ],
        &[
            "Rust drops the value in words here.",
            "Rust drops the value in maybe here.",
        ],
    );
    // Closure in the same body. ElaborateDrops leaves drop(_1).
    check(
        "alias_d_capture",
        &[("s2@L17:dot", "Rust drops the value in s2 here.", "Drop s2.")],
        &["Drop s2 if initialized."],
    );
}

#[test]
fn transfer_across_replacement_drop() {
    // bb5 assigns _14 = move _8 before drop(_4). Normal successor
    // bb7 assigns _4 = move _14. The guard failure cannot reach bb5.
    check(
        "arm_join_boundaries_1966",
        &[(
            "binding>saved@",
            "On this path, binding moves to saved.",
            "On this path, move binding to saved.",
        )],
        &["Copy binding to saved."],
    );
}

#[test]
fn iterator_payload_is_distinct_from_iterator() {
    // Iterator::next writes _11. The Some edge goes to bb14, where
    // _16 = move ((_11 as Some).0: String). _8 is still dropped.
    check(
        "c8_15_vec_for_by_value",
        &[
            (
                "(temporary)>s@",
                "the item from this iterator moves to s.",
                "move the item from this iterator to s.",
            ),
            (
                "(temporary)@L5:dot",
                "Rust drops this iterator here.",
                "drop this iterator.",
            ),
        ],
        &["iter moves to s.", "iter now holds", "Drop iter."],
    );
}

#[test]
fn for_loop_exit_is_not_the_imaginary_edge() {
    // '?2 contains bb9[0] and bb10, but not the real exit bb11[0].
    // The FalseEdge into the loop body is imaginary in both functions.
    check(
        "c8_04_vec_for_ref",
        &[(
            "v@L5:dot",
            "the shared borrow of v ends here.",
            "end shared borrow of v.",
        )],
        &["mutable borrow of v"],
    );
    check(
        "c8_05_vec_for_mut",
        &[
            (
                "v@L5:dot",
                "the mutable borrow of v ends here.",
                "end mutable borrow of v.",
            ),
            ("i@L4:dot", "writes a new value to *i.", "write to *i."),
        ],
        &["write to i."],
    );
}

#[test]
fn anonymous_product_parameter() {
    // first: _2 = move (_1.0), peek: _2 = &((*_1).0).
    check(
        "param_patterns",
        &[
            (
                "a@L3:dot",
                "a receives field 0 of argument 1",
                "Bind a from the caller’s field 0",
            ),
            (
                "s@L7:dot",
                "s receives a shared reference to field 0 behind argument 1",
                "Bind s from the caller’s field 0",
            ),
            (
                "name@L15:dot",
                "name receives field name of argument 1",
                "Bind name from the caller’s field name",
            ),
        ],
        &["a receives field 1", "s receives a mutable reference"],
    );
}

#[test]
fn try_success_and_let_else() {
    // Try::branch(move _4), _10 = copy ((_3 as Continue).0), _2 = copy _10.
    check(
        "c9_07_question_result_string",
        &[(
            "parse>n@",
            "the success value from ? is copied to n.",
            "copy the success value from ? to n.",
        )],
        &["val is copied to n.", "residual from ? is copied to n."],
    );
    check(
        "c6_08_let_else",
        &[(
            "s>x@",
            "the Some payload of s moves to x.",
            "move the Some payload of s to x.",
        )],
        &["On this path, s moves to x."],
    );
}

#[test]
fn captures_retain_their_mode() {
    // _7 = {closure} { list: move _1 } then spawn(move _7).
    check(
        "c13_04_thread_spawn_move",
        &[(
            "list>thread::spawn@",
            "list moves to the closure passed to spawn.",
            "Move list to the closure passed to spawn.",
        )],
        &["list moves to parameter 1 of spawn."],
    );
    // _5 = &_1 then _4 = {closure} { list: move _5 }.
    check(
        "c13_12_closure_borrow_then_use",
        &[(
            "list>only_borrows@",
            "captures a shared reference to list.",
            "Capture a shared reference to list in only_borrows.",
        )],
        &[
            "list moves to the closure",
            "A shared borrow of list starts here. A shared borrow of list starts here.",
        ],
    );
}

#[test]
fn source_only_when_destination_is_anonymous() {
    // inferred_element: _5 = move _2. The scratch tuple is unnamed.
    check(
        "aggregate_reborrow_1657",
        &[(
            "original@L33:dot",
            "moves the mutable reference out of original.",
            "Move out of original.",
        )],
        &["copies the mutable reference out of original."],
    );
}

// A one-letter binding must be changed as a whole word, never
// inside a verb. This is test stimulus selection only.
fn participant_range(text: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).find_map(|(i, _)| {
        let end = i + name.len();
        (!text[..i].chars().next_back().is_some_and(ident)
            && !text[end..].chars().next().is_some_and(ident))
        .then_some(i..end)
    })
}

#[test]
fn replay_and_mutate_every_kind() {
    let mut done = BTreeSet::new();
    for fixture in [
        "c4_06_nll_shared_then_mut",
        "c4_14_partial_move_field",
        "c6_07_if_let_else_string",
        "c4_15_mutate_copy_int",
        "c10_07_longest_inner_scope",
        "x02_mut_self_field_assign_plain",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (authority, approved) = render(dir.path(), fixture);
        let (xml, submitted) = render(dir.path(), fixture);
        let before = Document::parse(&authority).unwrap();
        let doc = Document::parse(&xml).unwrap();
        let validate = |s: &str, rows: &[Value]| replay::audit(&before, s, &approved, rows);
        validate(&xml, &submitted).unwrap();
        for (i, r) in submitted.iter().enumerate() {
            let kind = r["fact"]["kind"].as_str().unwrap();
            if !done.insert(kind.to_string()) {
                continue;
            }
            let node = doc
                .descendants()
                .filter(|n| n.is_element())
                .nth(r["node"].as_u64().unwrap() as usize)
                .unwrap();
            // Use the selected proof's range even on a multi-fact mark.
            // Fixtures contain no XML-sensitive identifiers.
            let change = |attr: &str, span: &str, replacement: String| {
                let start = r[span][0].as_u64().unwrap() as usize;
                let end = r[span][1].as_u64().unwrap() as usize;
                let mut text = node.attribute(attr).unwrap().to_owned();
                assert_ne!(&text[start..end], replacement);
                text.replace_range(start..end, &replacement);
                let mut m = xml.clone();
                m.replace_range(
                    node.attribute_node(attr).unwrap().range_value(),
                    &replay::escape(&text),
                );
                assert!(Document::parse(&m).is_ok());
                assert!(validate(&m, &submitted).is_err(), "{kind} accepted {attr}");
            };
            let fact = &r["fact"];
            let brief = r["brief"].as_str().unwrap();
            let explain = r["explain"].as_str().unwrap();
            let participant = [
                "/source/name",
                "/loan/source/name",
                "/holder/name",
                "/dest/name",
                "/place/name",
                "/callee",
            ]
            .iter()
            .find_map(|p| {
                fact.pointer(p)?
                    .as_str()
                    .filter(|n| participant_range(brief, n).is_some())
            })
            .unwrap();
            let wrong = participant_range(brief, participant).unwrap();
            let mut forged = brief.to_owned();
            forged.replace_range(wrong, "other_place");
            change(replay::BRIEF, "brief_range", forged);
            eprintln!("V2_MUTATION {kind} participant killed");
            let qualifier = if let Some(rest) = brief.strip_prefix("On this path, ") {
                rest.into()
            } else {
                format!("On the other path, {brief}")
            };
            change(replay::BRIEF, "brief_range", qualifier);
            eprintln!("V2_MUTATION {kind} qualifier killed");
            let target = [
                "/to/Place/name",
                "/to/Call/callee",
                "/loan/receiver/name",
                "/dest/name",
            ]
            .iter()
            .find_map(|p| {
                fact.pointer(p)?
                    .as_str()
                    .filter(|n| participant_range(explain, n).is_some())
            })
            .or_else(|| {
                explain
                    .contains("the return value")
                    .then_some("the return value")
            });
            let dest = match target {
                Some(t) => {
                    let mut text = explain.to_owned();
                    text.replace_range(participant_range(explain, t).unwrap(), "other_destination");
                    text
                }
                // A state, last use or join has no destination slot.
                // Add a directed transfer that this proof doesn't grant.
                None => format!("{explain} Move {participant} to other_destination."),
            };
            change(replay::TEXT, "range", dest);
            eprintln!("V2_MUTATION {kind} destination killed");
            let alternative = match kind {
                "Move" => explain.replace(" moves to ", " is copied to "),
                "Copy" => explain.replace(" is copied to ", " moves to "),
                "Borrow" | "End" if explain.contains("shared") => {
                    explain.replace("shared", "mutable")
                }
                "Reserve" | "Activate" | "End" | "Borrow" => explain.replace("mutable", "shared"),
                "Drop" | "StorageEnd" => format!("A shared borrow of {participant} starts here."),
                _ => format!("Rust drops the value in {participant} here."),
            };
            change(replay::TEXT, "range", alternative);
            eprintln!("V2_MUTATION {kind} kind killed");
            // Swap both styles and proof lists with a different mark,
            // leaving the surrounding drawing, identities and DOM intact.
            let other = doc
                .descendants()
                .find(|n| {
                    n.has_attribute(replay::IDS)
                        && n.attribute("data-rv-id") != node.attribute("data-rv-id")
                })
                .unwrap();
            let mut edits = vec![];
            for a in [replay::TEXT, replay::BRIEF, replay::IDS] {
                let left = node.attribute_node(a).unwrap().range_value();
                let right = other.attribute_node(a).unwrap().range_value();
                edits.push((left.clone(), &xml[right.clone()]));
                edits.push((right, &xml[left]));
            }
            edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
            let mut swapped = xml.clone();
            for (range, value) in edits {
                swapped.replace_range(range, value)
            }
            assert!(Document::parse(&swapped).is_ok());
            assert!(validate(&swapped, &submitted).is_err());
            eprintln!("V2_MUTATION {kind} attachment killed");
            let mut ids = xml.clone();
            ids.replace_range(
                node.attribute_node(replay::IDS).unwrap().range_value(),
                "999:0-1:0-1",
            );
            assert!(validate(&ids, &submitted).is_err());
            // Also reject a tampered typed submission with intact SVG.
            for field in ["kind", "to", "source", "loan"] {
                let mut altered = submitted.clone();
                altered[i]["fact"][field] = json!("wrong");
                assert!(validate(&xml, &altered).is_err());
            }
        }
    }
    let expected = BTreeSet::from(
        [
            "Move",
            "Copy",
            "Borrow",
            "Reserve",
            "Activate",
            "End",
            "Store",
            "Parameter",
            "Result",
            "WriteThrough",
            "Signature",
            "HeldThrough",
            "LastUse",
            "StorageEnd",
            "Drop",
            "Access",
            "Join",
        ]
        .map(str::to_owned),
    );
    assert_eq!(done, expected);
}

#[test]
fn folded_switch_cannot_be_given_a_straight_line_caption() {
    // _13 = &'?10 _4 borrows q. But the same physical dot also
    // represents an end on a single successor of switchInt(move _17).
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "alias_d_other");
    let doc = Document::parse(&svg).unwrap();
    let n = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some("q@L13:dot:last_use+static_lend"))
        .unwrap();
    assert!(n
        .attribute("data-rv-effect")
        .unwrap()
        .contains("bb2[0]~bb4[0]"));
    assert!(!n.has_attribute(replay::TEXT));
    assert!(!n.has_attribute(replay::BRIEF));
    assert!(!n.has_attribute(replay::IDS));
    assert!(!n
        .attribute("class")
        .unwrap_or("")
        .contains("tooltip-trigger"));
}

#[test]
fn drawing_keeps_partial_and_reference_identity_even_in_silence() {
    // _3 = move (_1.0: String) leaves the parent incomplete, and
    // _19 = &mut _1 creates a reference slot, not another owned String.
    for (fixture, mark, shape) in [
        (
            "c4_14_partial_move_field",
            "p@L9-10:line:full_privilege",
            "partial",
        ),
        (
            "c4_06_nll_shared_then_mut",
            "r3@L6-7:line:full_privilege",
            "reference",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, _) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        assert_eq!(n.attribute("data-rv-shape"), Some(shape));
    }
}

#[test]
fn arm_entry_must_be_the_exact_switch_successor() {
    // alternatives: '?8 (ra) includes bb4 but excludes bb6, '?9 (rb)
    // includes bb6 but excludes bb4. bb3[11] switches directly to these.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    for (mark, edge, holder) in [
        ("a@b14_p5@L79:dot", "bb3[11] -> bb6[0]", "ra"),
        ("b@b14_p5@L76:dot", "bb3[11] -> bb4[0]", "rb"),
    ] {
        let matching: Vec<_> = rows
            .iter()
            .filter(|r| r["mark"].as_str().unwrap().starts_with(mark))
            .collect();
        assert_eq!(matching.len(), 1);
        let r = matching[0];
        assert_eq!(r["arm"], edge);
        assert_eq!(r["fact"]["kind"], "End");
        assert_eq!(r["fact"]["loan"]["receiver"]["name"], holder);
        for key in ["explain", "brief"] {
            assert!(r[key].as_str().unwrap().starts_with("On this path, "));
        }
    }
}

#[test]
fn indexed_lenders_keep_projection_and_first_recipient() {
    // element_loans: _1 = [move _2, move _3] from two String::from returns.
    // _5 = &_1[_6], _8 = &_1[_9], _4 = (move _5, move _8).
    // The loans have distinct origins even though both borrow from data.
    check(
        "aggregate_hold_end_1941",
        &[
            (
                "String::from>data@b16_p0@L109:",
                "data[0] receives the value returned by String::from.",
                "Store String::from’s result in data[0].",
            ),
            (
                "String::from>data@b16_p0@L109:",
                "data[1] receives the value returned by String::from.",
                "Store String::from’s result in data[1].",
            ),
            (
                "data@b16_p0>pair@b16_p3.0@",
                "pair.0 receives a shared reference to the indexed element of data.",
                "Borrow the indexed element of data for pair.0",
            ),
            (
                "data@b16_p0>pair@b16_p3.1@",
                "pair.1 receives a shared reference to the indexed element of data.",
                "Borrow the indexed element of data for pair.1",
            ),
            (
                "data@b16_p0@L113:dot",
                "created for pair.0 ends here.",
                "created for pair.1 on return from read.",
            ),
        ],
        &[
            "pair.0 receives a shared reference to data.",
            "pair.1 receives a shared reference to data.",
        ],
    );
}

#[test]
fn elaborated_field_destructor_is_not_a_whole_drop() {
    // After move (_1.0: String), the normal ElaborateDrops ladder
    // runs drop((_1.1: String)), not drop(_1).
    check(
        "struct_partial_move_two",
        &[(
            "p.nick@L9:dot",
            "Rust drops the value in p.nick here.",
            "Drop p.nick.",
        )],
        &[
            "Drop p.name.",
            "Drop p.age.",
            "\"Drop p.\"",
            "Rust drops the value in p here.",
        ],
    );
}
#[test]
fn exit_selects_a_specific_destructor() {
    // bb4[1] sets _0 before bb4[7] drops _2. The other paths
    // instead reach bb9[2], whose destructor is guarded by _11.
    check(
        "arm_value_after_early_exit_1501",
        &[
            (
                "s@L9:dot:exit_path_drop",
                "On this path, Rust drops the value in s here.",
                "On this path, drop s.",
            ),
            (
                "s@L15:dot:owner_go_out_of_scope",
                "checks a drop flag and drops s",
                "Drop s if initialized.",
            ),
        ],
        &[],
    );
}

#[test]
fn permission_survives_every_path_to_the_stop() {
    // switchInt(move _2) -> [1: bb1, otherwise: bb6]. The selected
    // payload is a copy ((_1 as Some).0: u8), not a move. _1
    // remains initialized through the input to bb7 on both paths.
    check(
        "c6_06_if_let_copy",
        &[(
            "config_max@L2-3:line",
            "You can read the value in config_max here.",
            "config_max is readable.",
        )],
        &["config_max isn’t initialized on every path."],
    );
}

#[test]
fn census_requires_a_delivery_for_receipt_credit() {
    // longest writes _3 on return. A separate _print call takes
    // formatting arguments. Neither a store nor a source-only event
    // proves the latter transfer.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_07_longest_inner_scope", true);
    let rows = side["obligations"].as_array().unwrap();
    let stores: Vec<_> = rows
        .iter()
        .filter(|r| r["rule"] == "CENSUS.STORE")
        .collect();
    assert!(stores
        .iter()
        .any(|r| r["mode"] == "argument" && r["proof"].is_null()));
    assert!(stores.iter().filter_map(|r| r["proof"].as_u64()).any(|i| {
        let record = &side["records"][i as usize];
        let fact = &record["fact"];
        fact["kind"] == "Result"
            && fact["callee"] == "longest"
            && fact["dest"]["name"] == "result"
            && !record["delivery"].is_null()
    }));
}

#[test]
fn no_read_after_a_conditional_move() {
    // third: s3 is consumed by one arm and not the other. Borrowing
    // s3 just after the join gives E0382, irrespective of c's value.
    check(
        "arm_value_after_early_exit_1501",
        &[(
            "s3@L38-40:line",
            "Rust can’t prove s3 is initialized here, so you can’t read it.",
            "No read of s3 without definite initialization.",
        )],
        &["You can read the value in s3 here. Rust can’t prove s3"],
    );
}

#[test]
fn join_does_not_describe_the_replacement_as_unusable() {
    // moved_first: bb5[0] joins a moved and an initialized _4.
    // A flag gates the old drop before bb6[0] assigns _4 = move _5.
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "reassign_branch_value_1010");
    let same: Vec<_> = records
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("u@L32:dot:"))
        .collect();
    assert_eq!(
        same.iter()
            .map(|r| r["fact"]["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Join", "Drop", "Store"]
    );
    assert!(same[0]["explain"]
        .as_str()
        .unwrap()
        .starts_with("At the join, "));
    assert!(same[0]["brief"]
        .as_str()
        .unwrap()
        .starts_with("At the join, "));
    assert_eq!(same[1]["fact"]["flag"], true);
    assert_eq!(same[2]["explain"], "u now holds a value.");
}

#[test]
fn closure_receiver_is_separate_from_captured_loan() {
    // _3 = &_1, _2 = <... as Fn<(i32,)>>::call(move _3, move _4).
    check(
        "c13_01_closure_param",
        &[
            (
                "add_one>y@",
                "y receives the value returned by add_one.",
                "Store add_one’s result in y.",
            ),
            (
                "add_one@L3:call",
                "shared reference to the closure in add_one",
                "Borrow add_one for the call (shared).",
            ),
        ],
        &["parameter 2 of add_one", "returned by call."],
    );
    // _3 borrows _1 for the capture. _5 and _8 each borrow the
    // closure _2 for separate FnMut::call_mut receiver arguments.
    check(
        "c13_03_fnmut_counter",
        &[
            (
                "count>inc@",
                "captures a mutable reference to count",
                "Capture a mutable reference to count in inc.",
            ),
            (
                "inc@L4:call",
                "mutable reference to the closure in inc",
                "Borrow inc for the call (mutable).",
            ),
            (
                "count@L5:dot",
                "borrow of count ends when inc returns.",
                "End mutable borrow of count on return from inc.",
            ),
        ],
        &["parameter 2 of inc", "when call_mut returns."],
    );
}

#[test]
fn merged_uncertainty_does_not_describe_a_break_leg() {
    // for_loop reinitializes _2 at bb16[0], before the break.
    // At bb19[0] it joins the zero-iteration exit. A read immediately
    // before break compiles, but a read after the loop gets E0382.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/loop_always_breaks_1467");
    let doc = Document::parse(&svg).unwrap();
    for id in [
        "a@L19-20:branch_line:full_privilege",
        "e@L65-67:branch_line:full_privilege",
        "x@b13_p1@L149-150:branch_line:full_privilege",
    ] {
        let mut found = false;
        for node in doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(id))
        {
            found = true;
            assert!(!node
                .attribute(replay::TEXT)
                .unwrap_or("")
                .contains("can’t read"));
            assert!(!node
                .attribute(replay::BRIEF)
                .unwrap_or("")
                .contains("No read"));
        }
        assert!(found, "{id}");
    }
}

#[test]
fn formatting_arguments_have_distinct_shared_loans() {
    // for_destructure_1390: _85 = (move _86, move _87), then
    // &_80 and &_81 reach separate display builders via fields 0, 1.
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "for_destructure_1390");
    for (source, field) in [("name", 0), ("n", 1)] {
        assert!(records.iter().any(|r| {
            let fact = &r["fact"];
            fact["kind"] == "Borrow"
                && fact["loan"]["source"]["name"] == source
                && fact["loan"]["kind"] == "Shared"
                && fact["formatting"]["mac"] == "println"
                && fact["formatting"]["field"] == field
                && r["explain"].as_str().unwrap().contains(&format!(
                    "the println! macro borrows {source} by shared reference for formatting."
                ))
                && r["brief"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("borrow {source} for println! (shared)."))
        }));
    }
    // In c8_16_as_str the other loan is passed to as_str. Its region
    // survives the print, but it is not a formatting argument.
    let (_, records) = render(dir.path(), "c8_16_as_str");
    assert!(records.iter().any(|r| {
        let fact = &r["fact"];
        fact["kind"] == "Borrow"
            && fact["loan"]["source"]["name"] == "s"
            && fact["formatting"].is_null()
    }));
}
