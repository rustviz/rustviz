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
                "The value returned by String::from moves to p.name.",
                "Move String::from’s result to p.name.",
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
                "Activate mutable borrow of *r3 at push_str.",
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
            "When flag is true, binding moves to saved.",
            "When flag is true, move binding to saved.",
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
        "c8_05_vec_for_mut",
        "c5_03_build_user_shorthand",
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
                "/mode/Reborrow/source/name",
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
            let qualifier = if let Some(prefix) = r["label"].as_str() {
                brief.strip_prefix(prefix).unwrap().into()
            } else {
                format!("On the other path, {brief}")
            };
            change(replay::BRIEF, "brief_range", qualifier);
            eprintln!("V2_MUTATION {kind} qualifier killed");
            let target = [
                "/to/Place/name",
                "/to/Call/callee",
                "/receiver",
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
            "Relay",
            "Yielded",
            "Constant",
            "WriteThrough",
            "Signature",
            "HeldThrough",
            "LastUse",
            "CallerBoundary",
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
            let label = if holder == "ra" {
                "When flag is false, "
            } else {
                "When flag is true, "
            };
            assert!(r[key].as_str().unwrap().starts_with(label));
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
                "The value returned by String::from moves to data[0].",
                "Move String::from’s result to data[0].",
            ),
            (
                "String::from>data@b16_p0@L109:",
                "The value returned by String::from moves to data[1].",
                "Move String::from’s result to data[1].",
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
    // The argument now has a full trace: _19 = &(*(_15.0)),
    // from the tuple at bb5[13] and the borrow at bb5[12].
    let argument = stores.iter().find(|r| r["mode"] == "argument").unwrap();
    let actual = &side["records"][argument["proof"].as_u64().unwrap() as usize];
    assert_eq!(actual["fact"]["kind"], "Borrow");
    assert_eq!(actual["fact"]["formatting"]["passed"]["local"], 19);
    assert_eq!(actual["fact"]["loan"]["source"]["name"], "result");
    assert_eq!(
        actual["route"],
        json!(["bb5[12]", "bb5[13]", "bb5[19]", "bb5[20]"])
    );
    assert_eq!(actual["delivery"], "bb5[20]");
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
    assert_eq!(same[2]["explain"], "u now owns a String.");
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

#[test]
fn folded_borrows_keep_the_field_and_ordinal() {
    // summarize: _5 = &'?3 ((*_1).0: String), _6 = &'?4 ((*_1).1: String).
    // Both regions end on return from format, bb3[4] -> bb4[0].
    // The dot has a sample for the parameter boundary, plus both loans.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_03_trait_impl");
    let fields: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb3[4], bb4[0])")
        .collect();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0]["node"], fields[1]["node"]);
    for (field, issue, r) in [
        ("(*self).username", "bb0[4]", fields[0]),
        ("(*self).content", "bb0[6]", fields[1]),
    ] {
        assert_eq!(r["fact"]["loan"]["issue"], issue);
        for style in ["explain", "brief"] {
            assert!(r[style].as_str().unwrap().contains(field));
        }
    }
}

#[test]
fn folded_guard_requires_both_exits_of_the_real_borrow() {
    // The real Ref at bb5[1] is in '?6, the shallow fake Ref at
    // bb5[2] in '?7. '?6 = {bb5[1..=7], bb6[0..=3]}.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c6_10_match_guard", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["region"] == 6)
        .unwrap();
    assert_eq!(
        r["witness"],
        "Union([Edge(bb5[7], bb7[0]), Edge(bb6[3], bb6[4])])"
    );
    assert_eq!(r["fact"]["loan"]["issue"], "bb5[1]");
    for style in ["explain", "brief"] {
        assert!(r[style].as_str().unwrap().contains("both paths"));
    }
    assert!(rows.iter().all(|r| r["fact"]["loan"]["issue"] != "bb5[2]"));
    let mut covered = BTreeSet::new();
    for o in side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["proof"] == r["id"])
    {
        assert_eq!(o["role"], "BorrowEnd");
        covered.insert(o["member"].as_u64().unwrap());
    }
    assert_eq!(covered, BTreeSet::from([0, 1]));
}

#[test]
fn folded_panic_exit_does_not_make_the_normal_edge_universal() {
    // '?13 = {bb2[14..=29], bb5[0..=18]}. The asserted right hand
    // operand is (*_2). The failure call unwinds to bb7, never returns.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_01_box_deref");
    let same: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["loan"]["issue"] == "bb2[14]")
        .collect();
    assert_eq!(same.len(), 2);
    assert_eq!(same[0]["fact"]["kind"], "Borrow");
    assert_eq!(same[1]["fact"]["kind"], "End");
    assert_eq!(
        same[1]["witness"],
        "Union([Edge(bb2[29], bb4[0]), Edge(bb5[18], bb7[0])])"
    );
    assert!(same[1]["brief"].as_str().unwrap().contains("*y"));
    assert!(!same[1]["explain"].as_str().unwrap().contains("returns"));
}

#[test]
fn imaginary_predecessor_is_not_another_visit() {
    // '?2 includes bb7[0] but excludes bb8[0]. bb7's edge to bb8
    // is imaginary. Only the None edge actually enters bb8.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_03_vec_get_match");
    let end = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[6], bb8[0])")
        .unwrap();
    assert_eq!(end["arm"], "bb5[6] -> bb8[0]");
    assert_eq!(end["fact"]["loan"]["issue"], "bb3[6]");
    assert!(rows.iter().all(|r| r["witness"] != "Edge(bb7[0], bb8[0])"));
}

#[test]
fn caller_and_reborrow_boundaries_are_distinct() {
    // change: _3 = &'?3 mut (*_1). push_str(move _3, move _4)
    // returns to bb1. _1 is the parameter, not a local loan.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_13_change_then_use");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == "some_string"
        })
        .unwrap();
    assert_eq!(r["witness"], "Edge(bb0[7], bb1[0])");
    assert_eq!(r["fact"]["boundary"]["Reborrow"]["issue"], "bb0[2]");
    assert!(r["brief"].as_str().unwrap().contains("direct use"));
    assert!(rows.iter().any(|other| other["fact"]["kind"] == "End"
        && other["fact"]["loan"]["source"]["name"] == "*some_string"
        && other["node"] == r["node"]));
    assert!(rows.iter().all(|other| other["fact"]["kind"] != "End"
        || other["fact"]["loan"]["source"]["name"] != "some_string"));
}

#[test]
fn caller_uses_end_on_different_edges_of_short_circuit() {
    // Both width reads precede switchInt(_3). Height is read only in
    // bb1, from (*_1).1 and (*_2).1 respectively.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_09_can_hold");
    for (parameter, edges) in [
        (
            "self",
            "Union([Edge(bb0[6], bb2[0]), Edge(bb1[3], bb1[4])])",
        ),
        (
            "other",
            "Union([Edge(bb0[6], bb2[0]), Edge(bb1[5], bb1[6])])",
        ),
    ] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == parameter
            })
            .unwrap();
        assert_eq!(r["witness"], edges);
        assert_eq!(r["fact"]["boundary"], "Both");
        assert!(!r["explain"].as_str().unwrap().contains("borrow ends"));
    }
}

#[test]
fn caller_use_of_the_mutable_parameter_can_be_a_write() {
    // reset: ((*_1).0: u32) = const 0_u32. No subsequent uses of _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "x02_mut_self_field_assign_plain");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary")
        .unwrap();
    assert_eq!(r["fact"]["boundary"], "Direct");
    assert_eq!(r["fact"]["holder"]["name"], "self");
    assert_eq!(r["witness"], "Edge(bb0[0], bb0[1])");
    assert!(rows.iter().any(|other| other["node"] == r["node"]
        && other["fact"]["kind"] == "WriteThrough"
        && other["order"][1].as_u64() < r["order"][1].as_u64()));
}

#[test]
fn return_of_an_argument_does_not_end_the_callers_loan() {
    // longest: len on _5, _7 ends the reborrows, then _0 = copy _1
    // or _0 = copy _2. The two inputs share a lifetime, not a slot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_06_longest");
    for (parameter, issue) in [("x", "bb0[3]"), ("y", "bb1[3]")] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == parameter
            })
            .unwrap();
        let before = rows
            .iter()
            .find(|v| {
                v["fact"]["kind"] == "End"
                    && v["fact"]["loan"]["issue"] == issue
                    && v["body"] == r["body"]
            })
            .unwrap();
        assert!(before["id"].as_u64() < r["id"].as_u64());
        assert_eq!(before["fact"]["returning"]["Named"], "len");
        assert_eq!(r["fact"]["boundary"], "Both");
    }
}

#[test]
fn borrow_precedes_the_switch_even_without_a_fork_sample() {
    // _4 = &'?4 _1 precedes discriminant((*_4)) and the switch.
    // The None arm cannot suppress this common borrow.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c6_05_match_on_ref");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb2[4]")
        .unwrap();
    assert!(r["arm"].is_null());
    assert_eq!(r["fact"]["loan"]["source"]["name"], "opt");
    assert!(r["context"].as_str().unwrap().contains("Before(bb2[7])"));
}

#[test]
fn same_terminal_keeps_the_second_parse_end() {
    // sum: _... = &'?... (*_2), parse returns bb5[12] -> bb8.
    // Only the first parse's success path reaches the second.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "x15_question_in_main_style");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[12], bb8[0])")
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "*b");
    assert_eq!(r["label"], "When ? succeeds, ");
    assert_eq!(r["fact"]["returning"]["Named"], "parse");
    assert!(rows.iter().any(|v| v["fact"]["kind"] == "CallerBoundary"
        && v["fact"]["holder"]["name"] == "b"
        && v["label"] == "On the early return from ?, "));
}

#[test]
fn reservation_for_an_array_precedes_unsizing() {
    // _5 = &'?2 mut _1. _4 = move _5 as &mut [i32] by Unsize.
    // The first use of _5 is the cast, not sort_by_key(move _4, ...).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_11_sort_by_key_fnmut");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Reserve" && r["fact"]["loan"]["issue"] == "bb0[9]")
        .unwrap();
    assert_eq!(r["fact"]["slice_coercion"], true);
    assert!(r["evidence"]
        .as_str()
        .unwrap()
        .contains("activation bb0[10]"));
    assert!(r["brief"].as_str().unwrap().contains("slice coercion"));
}

#[test]
fn unused_caller_parameter_has_no_last_read() {
    // The default method calls String::from with a constant, then
    // returns. It has no use of the argument _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_04_trait_default");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary" && r["fact"]["boundary"] == "Unused")
        .unwrap();
    assert_eq!(r["fact"]["holder"]["name"], "self");
    assert!(r["brief"].as_str().unwrap().contains("unused"));
    assert!(rows
        .iter()
        .all(|other| other["body"] != r["body"] || other["fact"]["kind"] != "LastUse"));
}

#[test]
fn formatting_borrows_the_parameter_slot() {
    // notify: _6 = &'?3 _1, not &(*_1). The formatter receives
    // a reference to the parameter, itself an &impl Display.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_05_impl_trait_param");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary")
        .unwrap();
    assert_eq!(r["fact"]["boundary"]["BorrowSlot"]["issue"], "bb0[5]");
    assert_eq!(r["witness"], "Edge(bb2[4], bb3[0])");
}

#[test]
fn arrivals_precede_new_borrows_on_the_selected_leg() {
    // arms: 1 -> bb4, then falseEdge(real:bb5, ...), _... = &s.
    // The old mutable borrow ends at entry, before the shared Ref.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1662_arm_loan_kinds");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "End"
                && r["witness"] == "Edge(bb1[10], bb4[0])"
                && r["fact"]["loan"]["kind"] == "Mutable"
        })
        .unwrap();
    assert!(rows.iter().any(|v| v["node"] == r["node"]
        && v["arm"] == r["arm"]
        && v["witness"] == "Point(At(bb5[1]))"
        && v["fact"]["kind"] == "Borrow"
        && v["fact"]["loan"]["kind"] == "Shared"
        && v["id"].as_u64() > r["id"].as_u64()));
}

#[test]
fn explicit_variant_label_belongs_to_the_selected_edge() {
    // The switch on discriminant(third) selects None (0) at bb8.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_03_vec_get_match");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[6], bb8[0])")
        .unwrap();
    assert_eq!(r["label"], "In the None arm, ");
    assert_eq!(r["cue"]["Enum"]["value"], "0");
    for style in ["explain", "brief"] {
        assert!(r[style].as_str().unwrap().starts_with("In the None arm, "));
    }
}

#[test]
fn closure_print_borrows_the_captured_field_in_its_own_body() {
    // main bb3[6] moves list directly into field 0. Another main
    // takes &_1 at bb3[4] and populates field 0 from _5 at bb3[5].
    // The respective child uses _1.0 and *(*_1).0. Both regions
    // exclude bb3[0] on return from _print inside the closure.
    for (file, at, via, projection) in [
        (
            "c13_04_thread_spawn_move",
            "bb3[6]",
            Value::Null,
            json!([{"field":0}]),
        ),
        (
            "c13_12_closure_borrow_then_use",
            "bb3[5]",
            json!("bb3[4]"),
            json!(["deref",{"field":0},"deref"]),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), file);
        let inner: Vec<_> = rows.iter().filter(|r| !r["capture"].is_null()).collect();
        assert_eq!(inner.len(), 2);
        for r in &inner {
            assert_ne!(r["body"], r["capture"]["outer"]);
            assert_eq!(r["capture"]["field"], 0);
            assert_eq!(r["capture"]["column"]["local"], 1);
            assert_eq!(r["capture"]["via_ref"], via);
            assert_eq!(r["capture"]["aggregate"], at);
            assert_eq!(r["fact"]["loan"]["source"]["id"]["projection"], projection);
            assert_eq!(r["fact"]["loan"]["source"]["name"], "the captured list");
            assert!(r["mark"].as_str().unwrap().starts_with("list@"));
            for key in ["brief", "explain"] {
                assert!(r[key].as_str().unwrap().starts_with("Inside the closure, "));
            }
        }
        assert_eq!(inner[0]["fact"]["kind"], "Borrow");
        assert_eq!(inner[0]["witness"], "Point(At(bb0[4]))");
        assert_eq!(inner[1]["fact"]["kind"], "End");
        assert_eq!(inner[1]["witness"], "Edge(bb2[4], bb3[0])");
    }
}

#[test]
fn reference_parameter_copy_and_return_of_its_consumer() {
    // The closure body copies _2 into _3, then calls Add::add(move
    // _3, const 1). There is no further direct use of _2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_06_iter_map_collect");
    let r = rows
        .iter()
        .find(|r| r["fact"]["boundary"]["Staged"]["read"] == "bb0[1]")
        .unwrap();
    assert_eq!(r["fact"]["holder"]["name"], "x");
    assert_eq!(r["fact"]["boundary"]["Staged"]["callee"], "add");
    assert_eq!(r["witness"], "Edge(bb0[2], bb1[0])");
    assert!(rows.iter().any(|v| v["node"] == r["node"]
        && v["witness"] == "Point(At(bb0[1]))"
        && v["fact"]["kind"] == "LastUse"
        && v["id"].as_u64() < r["id"].as_u64()));
}

#[test]
fn selected_exit_keeps_each_retiring_participant() {
    // The early return is bb12, selected by Eq(copy item, 32_u8).
    // Both '?3 and '?4 include bb10[8] and exclude bb12[0].
    // The &str variant then borrows *s afresh, at bb12[4].
    for file in ["c4_07_first_word_loop", "c4_09_first_word_str"] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), file);
        let ends: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb10[8], bb12[0])")
            .collect();
        assert_eq!(ends.len(), 2);
        assert_eq!(ends[0]["node"], ends[1]["node"]);
        for (end, src) in ends.iter().zip(["*s", "*bytes"]) {
            assert_eq!(end["fact"]["loan"]["source"]["name"], src);
            assert_eq!(end["label"], "When item == 32, ");
            assert_eq!(end["arm"], "bb10[8] -> bb12[0]");
            assert!(end["mark"]
                .as_str()
                .unwrap()
                .contains("exit_path_scope_end"));
        }
        assert!(rows.iter().any(|v| v["node"] == ends[0]["node"]
            && v["fact"]["kind"] == "CallerBoundary"
            && v["id"].as_u64() > ends[1]["id"].as_u64()));
    }
}

#[test]
fn iterator_none_releases_the_input_and_the_result_reborrow() {
    // _2 = as_bytes(move _3), _8 = &'?4 (*_2). next returns None
    // into bb9. The real successor bb11 excludes both '?3 and '?4.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_07_first_word_loop");
    let end = rows
        .iter()
        .find(|r| r["fact"]["link"]["call"] == "bb0[3]")
        .unwrap();
    assert_eq!(end["fact"]["link"]["callee"], "as_bytes");
    assert_eq!(end["fact"]["link"]["input"]["source"]["name"], "*s");
    assert_eq!(end["fact"]["loan"]["source"]["name"], "*bytes");
    assert_eq!(end["witness"], "Edge(bb9[0], bb11[0])");
    assert_eq!(end["label"], "When next returns None, ");
    assert!(rows.iter().any(|other| other["node"] == end["node"]
        && other["witness"] == end["witness"]
        && other["fact"]["loan"] == end["fact"]["link"]["input"]));
}

#[test]
fn folded_question_does_not_put_a_failure_on_the_common_borrow() {
    // Borrow bb0[6] precedes Try::branch. bb7[1] is residual-only.
    // The early release and common prefix share one physical dot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c9_04_question_option");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["source"]["name"] == "*v"
                && r["witness"] == "Point(At(bb0[6]))"
        })
        .unwrap();
    assert!(r["label"].is_null());
    assert!(rows
        .iter()
        .filter(|v| v["node"] == r["node"])
        .all(|v| v["fact"]["kind"] != "End" && v["arm"].is_null()));
    assert!(rows.iter().any(|v| v["fact"]["kind"] == "End"
        && v["label"] == "When ? succeeds, "
        && v["witness"] == "Edge(bb6[9], bb6[10])"));
}

#[test]
fn qualified_payload_borrow_keeps_its_receiver_and_deref() {
    // deref_payload: bb3[1] _7 = &'?10 (*(((_2.0) as Some).0)).
    // The region excludes bb6 after _print at bb5[4].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_part_loan_titles");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["receiver"]["name"] == "x"
                && r["fact"]["loan"]["issue"] == "bb3[1]"
                && r["witness"] == "Edge(bb5[4], bb6[0])"
        })
        .unwrap();
    assert_eq!(r["label"], "In the Some arm, ");
    for style in ["brief", "explain"] {
        let sentence = r[style].as_str().unwrap();
        assert!(sentence.contains("*(the Some payload of s.v)"));
        assert!(sentence.split_whitespace().count() <= 25);
    }
}

#[test]
fn switch_literals_and_integer_complements_name_the_selected_arm() {
    // _3 is a remainder, not an enum discriminant. Its switch
    // selects bb4 for 0 and bb5 for 1, leading to bb7 and bb6.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_11_unreachable_arm");
    for (arm, label) in [
        ("bb2[3] -> bb4[0]", "In the 0 arm, "),
        ("bb2[3] -> bb5[0]", "In the 1 arm, "),
    ] {
        assert!(rows.iter().any(|r| r["arm"] == arm && r["label"] == label));
    }
    // _4 = Ne(move _5, const 0_i32). False selects bb8.
    let (_, rows) = render(dir.path(), "m_14_while_counter");
    assert!(rows
        .iter()
        .any(|r| r["arm"] == "bb2[4] -> bb8[0]" && r["label"] == "When number == 0, "));
    assert!(rows
        .iter()
        .any(|r| r["arm"] == "bb2[4] -> bb3[0]" && r["label"] == "When number != 0, "));
}

#[test]
fn possible_loan_requires_different_incoming_states() {
    // conditional: _6 = &'?8 _2 only in bb4. bb5 instead borrows
    // _3 at bb5[1]. Both regions include bb7[6], neither includes
    // bb8[0]. _10 = &'?11 _4 *after* the merge is unconditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let ends: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb7[6], bb8[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["possible"]["join"] == "bb6[0]"
        })
        .collect();
    for (src, present, absent) in [("a", "bb4[1]", "bb5[4]"), ("b", "bb5[4]", "bb4[1]")] {
        let r = ends
            .iter()
            .find(|r| r["fact"]["loan"]["source"]["name"] == src)
            .unwrap();
        assert_eq!(r["fact"]["possible"]["present"], present);
        assert_eq!(r["fact"]["possible"]["absent"], absent);
        assert!(r["arm"].is_null());
        for style in ["brief", "explain"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains("possible shared borrow"));
        }
        assert!(rows.iter().any(|v| v["body"] == r["body"]
            && v["witness"] == r["witness"]
            && v["fact"]["loan"]["source"]["name"] == "c"
            && v["fact"]["possible"].is_null()));
    }
}

#[test]
fn unused_slot_keeps_both_abi_boundaries_and_later_numbers() {
    // The empty body has _1: &String, then _0 = () and return.
    // store_second has _: &mut ..., second: &mut ... and src: &... .
    // The unnamed first slot must not become the second slot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["boundary"] == "Unused"
                && r["witness"] == "Point(Before(bb0[1]))"
                && r["fact"]["holder"]["name"] == "parameter 1"
        })
        .unwrap();
    assert!(rows.iter().any(|v| v["node"] == r["node"]
        && v["fact"]["kind"] == "Parameter"
        && v["witness"] == "Point(Before(bb0[0]))"
        && v["id"].as_u64() < r["id"].as_u64()));
    let (_, rows) = render(dir.path(), "alias_d_other");
    for (slot, name) in [(0, "parameter 1"), (1, "second"), (2, "src")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == name)
            .unwrap();
        assert_eq!(r["fact"]["slot"], slot);
        assert_eq!(
            r["fact"]["boundary"],
            if slot == 0 { "Unused" } else { "Direct" }
        );
    }
}

#[test]
fn no_later_alias_use_in_the_selected_tuple_arm() {
    // tuple_arms: _4 = (move _5, move _6), references to o and p.
    // First discriminant selects Some, second None. _10 = move _1,
    // FakeRead(_10), then no actual use of either m or m2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_local_ref_caller_end_1502");
    let r = rows
        .iter()
        .find(|r| r["fact"]["boundary"]["Alias"]["read"] == "bb6[3]")
        .unwrap();
    assert_eq!(r["fact"]["boundary"]["Alias"]["alias"]["name"], "m2");
    assert_eq!(r["fact"]["holder"]["name"], "m");
    assert_eq!(r["label"], "In the (Some, None) arm, ");
    assert_eq!(r["witness"], "Edge(bb6[4], bb6[5])");
    assert!(r["brief"].as_str().unwrap().contains("m or m2"));
    assert!(!r["explain"].as_str().unwrap().contains("borrow ends"));
}

#[test]
fn reassigning_the_pointer_is_not_an_alternative_issue() {
    // branch: _5 = &'?7 (*_4) before the conditional. One side
    // assigns _4 = move _8 but keeps _5. Losing the path through
    // _4 in Borrows does not make the initial issue conditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "reborrow_outlives_repoint_1182");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["source"]["name"] == "*w"
                && r["fact"]["loan"]["issue"] == "bb2[5]"
                && r["fact"]["loan"]["receiver"]["name"] == "kept"
        })
        .unwrap();
    assert!(!rows.iter().any(|v| v["body"] == r["body"]
        && v["fact"]["kind"] == "End"
        && v["fact"]["loan"]["issue"] == "bb2[5]"
        && v["witness"] == "Edge(bb8[4], bb9[0])"));
}

#[test]
fn terminal_proposal_cannot_suppress_common_reservation() {
    // bb1[3] reserves before the Try::branch switch. The same dot
    // also carries a residual-only end and exit destruction.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "fub3_reserved_end");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Reserve"
                && r["fact"]["loan"]["source"]["name"] == "out"
                && r["fact"]["loan"]["issue"] == "bb1[3]"
        })
        .unwrap();
    assert!(r["label"].is_null());
    assert!(r["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb5[0], bb7[0])"));
}

#[test]
fn return_components_distinguish_separate_copies_of_the_same_binding() {
    // square: _2 = copy _1, _3 = copy _1, then
    // _0 = Rectangle { width: move _2, height: move _3 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_08_assoc_fn_square", true);
    let rows = side["records"].as_array().unwrap();
    for (index, read, name) in [(0, "bb0[1]", "width"), (1, "bb0[3]", "height")] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Copy"
                    && r["fact"]["source"]["name"] == "size"
                    && r["route"] == json!([read, "bb0[4]"])
            })
            .unwrap();
        assert_eq!(r["role"], "arrow");
        let part = &r["fact"]["to"]["Place"];
        assert_eq!(
            part["id"],
            json!({"local":0,"projection":[{"field":index}]})
        );
        assert_eq!(part["components"][0]["Field"]["field"], name);
        for style in ["explain", "brief"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains(&format!("field {name} of the return value")));
        }
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "copy"));
    }
    assert!(rows
        .iter()
        .all(|r| r["explain"] != "This copies the value in size."));
}

#[test]
fn implicit_return_and_named_component_are_distinct_result_edges() {
    // summarize: _0 = String::from(...) -> bb1. In main the same
    // function supplies a temporary for Article { title: move _2 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_04_trait_default");
    let returned = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["id"]["local"] == 0)
        .unwrap();
    assert_eq!(returned["witness"], "Edge(bb0[0], bb1[0])");
    assert_eq!(returned["brief"], "Return String::from’s result.");
    let title = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == "a.title")
        .unwrap();
    assert_eq!(title["route"], json!(["bb0[2]", "bb1[0]"]));
    assert_eq!(
        title["fact"]["dest"]["components"][0]["Field"]["adt"],
        "Article"
    );
}

#[test]
fn nested_scratch_products_preserve_each_projection() {
    // array: _8 = &'?5 (*_3), _5 = (move _6, move _8), _4 = [move _5].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_operand_loans_1657");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow" && r["route"] == json!(["bb0[16]", "bb0[17]", "bb0[20]"])
        })
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "*r");
    let to = &r["fact"]["to"]["Place"];
    assert_eq!(to["name"], "refs[0].1");
    assert_eq!(
        to["components"],
        json!([{"Array":{"index":0,"length":1}},{"Tuple":1}])
    );
    assert_eq!(to["ty"], "SharedRef");
}

#[test]
fn index_reborrow_names_the_consumer_without_identifying_the_two_loans() {
    // Each shared input to Index::index returns a new reference
    // which is in turn reborrowed. Both input regions end at the
    // same call, yet one supplies hello and the other world.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_08_string_slices");
    for (name, issue, call, temp, store) in [
        ("hello", "bb1[4]", "bb1[7]", 3, "bb2[2]"),
        ("world", "bb2[7]", "bb2[10]", 7, "bb3[2]"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["role"] == "arrow" && r["route"] == json!([issue, call, store]))
            .unwrap();
        let proof = &r["fact"]["via"]["Selection"];
        assert_eq!(proof["operation"], "Index");
        assert_eq!(
            proof["selected"],
            json!({"local":temp,"projection":["deref"]})
        );
        assert_eq!(proof["reborrow"], true);
        assert_eq!(r["fact"]["dest"]["name"], name);
        let end = rows
            .iter()
            .find(|r| r["witness"] == "Edge(bb6[4], bb7[0])" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(end["fact"]["purpose"]["selection"], *proof);
        assert!(end["fact"]["loan"]["receiver"].is_null());
        for style in ["brief", "explain"] {
            assert!(end[style]
                .as_str()
                .unwrap()
                .contains(&format!("used for {name}")));
        }
    }
}

#[test]
fn indexing_may_copy_the_referent_instead_of_the_vector() {
    // bb3: _6 = &_1, _5 = Index::index(move _6, const 0_usize)
    // bb4: _4 = copy (*_5). The arrow starts at _1, not _5.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_07_vec_index_copy");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "v>first@L3:arrow:copy")
        .unwrap();
    assert_eq!(r["route"], json!(["bb3[5]", "bb3[6]", "bb4[0]"]));
    assert_eq!(r["witness"], "Edge(bb3[6], bb4[0])");
    assert_eq!(r["fact"]["via"]["Selection"]["reborrow"], false);
    assert_eq!(
        r["explain"],
        "first gets a copy of the value selected by indexing v."
    );
}

#[test]
fn selected_payload_requires_both_the_return_and_the_extraction_leg() {
    // bb5[3] _5 = pop(move _6) -> bb6. switchInt(move _7)
    // selects bb7 for 1, then bb8[1] _8 = copy ((_5 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "m_05_while_let_pop", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["mark"] == "pop>top@L3:arrow:copy")
        .unwrap();
    assert_eq!(r["route"], json!(["bb5[3]", "bb6[3]", "bb7[0]", "bb8[1]"]));
    assert_eq!(r["arm"], "bb6[3] -> bb7[0]");
    assert_eq!(
        r["fact"]["via"]["Payload"]["source"],
        json!({"local":5,"projection":[{"downcast":1},{"field":0}]})
    );
    assert_eq!(
        r["explain"],
        "In the Some arm, top receives a copy of the payload from pop’s result."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Result"
            && o["proof"] == r["id"]
            && o["stmt"].is_null()
            && o["result_arrow"] == json!([3, 2])));
}

#[test]
fn only_the_outer_macro_result_initializes_the_binding() {
    // _1 = box_assume_init_into_vec_unsafe(move _2) -> bb3.
    // _5 = format(move _6) -> bb8. Only _4 = must_use(move _5)
    // writes the user binding, with successful return to bb9.
    let dir = tempfile::tempdir().unwrap();
    for (program, origin, call, normal, name) in [
        ("c8_07_vec_index_copy", "Vector", "bb2[1]", "bb3[0]", "v"),
        ("c8_10_format_macro", "Formatted", "bb8[3]", "bb9[0]", "s"),
    ] {
        let (_, side) = render_with_census(dir.path(), program, true);
        let rows: Vec<_> = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["fact"]["origin"][origin].is_null())
            .collect();
        assert_eq!(rows.len(), 1);
        let r = rows[0];
        assert_eq!(r["role"], "dot");
        assert_eq!(r["witness"], format!("Point(AfterNormal({call}))"));
        assert_eq!(r["fact"]["origin"][origin]["normal"], normal);
        assert_eq!(r["fact"]["dest"]["name"], name);
        for role in ["Transport", "Result"] {
            // Exactly one outer result and one whole receipt. Separate
            // indexed inputs can never count as a second whole vector.
            assert_eq!(
                side["obligations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|o| o["role"] == role
                        && o["proof"] == r["id"]
                        && o["operand_member"].is_null())
                    .count(),
                1
            );
        }
    }
}

#[test]
fn both_return_paths_reborrow_the_index_result_twice() {
    // Prefix: _23 = Index::index(move _24, ...), _22 = &(*_23),
    // _0 = &(*_22). Full range: _28, then _27, then _0.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_09_first_word_str");
    for (issue, call, first, ret, cue) in [
        (
            "bb12[4]",
            "bb12[10]",
            "bb13[2]",
            "bb13[3]",
            "When item == 32, ",
        ),
        (
            "bb11[10]",
            "bb11[13]",
            "bb15[2]",
            "bb15[3]",
            "When next returns None, ",
        ),
    ] {
        let r = rows
            .iter()
            .find(|r| r["route"] == json!([issue, call, first, ret]))
            .unwrap();
        let proof = &r["fact"]["via"]["Selection"];
        assert_eq!(proof["through"], json!([first]));
        assert_eq!(proof["input"]["name"], "*s");
        assert_eq!(r["label"], cue);
        assert_eq!(r["fact"]["dest"]["id"]["local"], 0);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .contains("returns a shared reference"));
    }
}

#[test]
fn a_call_result_can_supply_a_later_argument_through_a_reborrow() {
    // _8 = &_1, _7 = &(*_8), _6 = Deref::deref(move _7),
    // _5 = &(*_6), _4 = largest(move _5). The source doesn't
    // stand for the result or the formal parameter.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_01_largest_generic");
    let r = rows.iter().find(|r| r["fact"]["kind"] == "Relay").unwrap();
    assert_eq!(r["role"], "call");
    assert_eq!(
        r["fact"]["mode"]["Reborrow"]["source"]["name"],
        "number_list"
    );
    assert_eq!(r["fact"]["receiver"], "largest");
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["fact"]["passed"]["local"], 5);
    assert_eq!(r["witness"], "Edge(bb3[9], bb4[0])");
    assert_eq!(
        r["route"],
        json!(["bb3[7]", "bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]"])
    );
    // Only string1 goes through as_str. string2 is a reborrow
    // of the named reference itself, used as the second input.
    let (_, rows) = render(dir.path(), "c10_06_longest");
    let relays: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Relay")
        .collect();
    assert_eq!(relays.len(), 1);
    let r = relays[0];
    assert_eq!(r["route"], json!(["bb1[8]", "bb1[9]", "bb2[0]", "bb2[4]"]));
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["fact"]["receiver"], "longest");
    assert_eq!(r["fact"]["callee"], "as_str");
    let first = rows
        .iter()
        .find(|v| v["node"] == r["node"] && v["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(first["fact"]["loan"]["source"]["name"], "string1");
    assert!(first["id"].as_u64() < r["id"].as_u64());
}

#[test]
fn extract_the_correct_part_of_a_call_result() {
    // address = copy (_7.0: *const i32). n = copy (*(_10.1: &i32)).
    // The latter reads the referent, not the reference or whole tuple.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_reborrow_1657");
    let address = rows
        .iter()
        .find(|r| r["route"] == json!(["bb0[21]", "bb1[1]"]))
        .unwrap();
    let field = &address["fact"]["via"]["Projection"];
    assert_eq!(
        field["source"],
        json!({"local":7,"projection":[{"field":0}]})
    );
    assert_eq!(field["mode"], "Copy");
    let n = rows
        .iter()
        .find(|r| r["route"] == json!(["bb1[14]", "bb2[1]"]))
        .unwrap();
    assert_eq!(
        n["fact"]["via"]["Projection"]["source"],
        json!({"local":10,"projection":[{"field":1},"deref"]})
    );
    assert_eq!(
        n["explain"],
        "n gets a copy of the value behind field 1 of unwrap’s result."
    );
    // bb11[1] _25 = unwrap(...). On the real successor of
    // bb12's false edge, _24 = move _25[0 of 1].
    let (_, rows) = render(dir.path(), "code_panel_colours_1189_1190");
    let w = rows
        .iter()
        .find(|r| r["route"] == json!(["bb11[1]", "bb13[1]"]))
        .unwrap();
    assert_eq!(w["fact"]["via"]["Projection"]["mode"], "Move");
    assert_eq!(w["brief"], "Move element 0 of unwrap’s result to w.");
}

#[test]
fn direct_result_reads_can_cross_storage_cleanup_or_feed_a_field() {
    // opaque_reborrow: _7 = fallback(...); StorageDead(_8); _5 = &(*_7).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let r = rows
        .iter()
        .find(|r| {
            r["route"] == json!(["bb4[3]", "bb5[1]"]) && r["fact"]["dest"]["name"] == "source"
        })
        .unwrap();
    assert_eq!(r["fact"]["via"], "Reborrow");
    assert_eq!(r["label"], "When flag is false, ");
    // _15 = longest(...), _14 = &(*_15), (_4.0: &String) = move _14.
    let (_, rows) = render(dir.path(), "alias_d_capture");
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb4[13]", "bb5[0]", "bb5[3]"]))
        .unwrap();
    assert_eq!(
        r["fact"]["dest"]["id"],
        json!({"local":4,"projection":[{"field":0}]})
    );
    assert_eq!(r["fact"]["via"], "Reborrow");
    assert_eq!(r["brief"], "Reborrow longest’s result for h.r.");
}

#[test]
fn a_closure_result_can_move_directly_to_a_parameter() {
    // _3 = Fn::call(move _4, move _5) returns to bb1.
    // _2 = whole(move _3, const true). The ABI argument tuple of
    // Fn::call must not be confused with the actual input to whole.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1595_struct_arm_parts_moved");
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb0[9]", "bb1[2]"]) && r["fact"]["kind"] == "Relay")
        .unwrap();
    assert_eq!(r["fact"]["mode"]["Direct"], "Move");
    assert_eq!(r["fact"]["passed"]["local"], 3);
    assert_eq!(r["fact"]["receiver"], "whole");
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["brief"], "Move mk’s result to parameter 1 of whole.");
}

#[test]
fn distinguish_for_setup_from_the_reference_next_yields() {
    // _6 or _7 is the fresh iterator moved from IntoIterator's
    // result. Its next call in bb6 returns a Some payload on bb10,
    // copied into _14 (shared) or moved into _15 (mutable).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, setup, kind, source, iterator, mode) in [
        ("c8_04_vec_for_ref", "bb3[4]", "SharedRef", 9, 6, "shared"),
        ("c8_05_vec_for_mut", "bb3[5]", "MutRef", 10, 7, "mut"),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let yielded: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "Yielded")
            .collect();
        assert_eq!(yielded.len(), 1);
        let r = yielded[0];
        assert_eq!(r["role"], "arrow");
        assert_eq!(r["fact"]["setup"][0], setup);
        assert_eq!(r["fact"]["iterator"]["local"], iterator);
        assert_eq!(r["fact"]["dest"]["name"], "i");
        assert_eq!(r["fact"]["dest"]["ty"], kind);
        assert_eq!(r["fact"]["item"]["local"], source);
        assert_eq!(r["witness"], "Point(At(bb10[1]))");
        assert_eq!(
            r["route"],
            json!(["bb6[6]", "bb7[3]", "bb10[0]", "bb10[1]"])
        );
        assert_eq!(r["label"], "When next returns Some, ");
        assert!(rows.iter().any(|v| v["role"] == "dot"
            && v["fact"]["loan"]["issue"] == setup
            && v["fact"]["kind"] == "Borrow"
            && v["label"].is_null()
            && v["node"] != r["node"]));
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == mode));
    }
}

#[test]
fn iteration_tracks_the_deref_reborrow_and_selected_payload_separately() {
    // _8 = DerefMut(move _9), _7 = &mut (*_8), _6 = iter_mut(move _7).
    // IntoIterator consumes _6, and the synthetic _10 is assigned
    // before the loop. _18 = move ((_13 as Some).0: &mut i32).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_08_iter_mut");
    let input = rows.iter().find(|r| r["fact"]["kind"] == "Relay").unwrap();
    assert_eq!(input["role"], "call");
    assert_eq!(input["fact"]["mode"]["Reborrow"]["kind"], "Mutable");
    assert_eq!(input["fact"]["receiver"], "iter_mut");
    assert_eq!(
        input["route"],
        json!(["bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]"])
    );
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Yielded")
        .unwrap();
    assert_eq!(r["role"], "arrow");
    assert_eq!(
        r["fact"]["setup"],
        json!(["bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]", "bb5[1]", "bb6[3]"])
    );
    assert_eq!(r["fact"]["item"]["local"], 13);
    assert_eq!(r["fact"]["dest"]["id"]["local"], 18);
    assert_eq!(
        r["route"],
        json!(["bb8[6]", "bb9[3]", "bb12[0]", "bb12[1]"])
    );
    for style in ["brief", "explain"] {
        assert!(r[style].as_str().unwrap().contains("mutable reference"));
        assert!(r[style].as_str().unwrap().contains("iter_mut"));
    }
}

#[test]
fn returned_field_reference_keeps_both_borrow_sites() {
    // _2 = &'?3 ((*_1).0: T); _0 = &'?4 (*_2).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_02_generic_struct_method", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["fact"]["usage"]["Return"]["region"] == 4)
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "(*self).x");
    assert_eq!(r["fact"]["loan"]["region"], 3);
    assert_eq!(r["fact"]["to"], "Return");
    assert_eq!(
        r["fact"]["usage"]["Return"]["via"],
        json!({"local":2,"projection":["deref"]})
    );
    assert_eq!(r["route"], json!(["bb0[1]", "bb0[2]"]));
    assert_eq!(r["fact"]["usage"]["Return"]["second"]["at"], "bb0[2]");
    assert_eq!(
        r["explain"],
        "This function takes a shared reference to (*self).x and returns a shared reborrow."
    );
    assert_eq!(
        r["brief"],
        "Borrow (*self).x (shared), return a shared reborrow."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "return"));
}

#[test]
fn loop_input_is_the_argument_to_into_iterator_and_precedes_every_item() {
    // _6 = &'?2 mut _1 followed by IntoIterator::into_iter(move _6).
    // This setup precedes the first test, including the empty case.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c8_05_vec_for_mut", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["usage"]["Loop"]["into"] == "bb3[6]")
        .unwrap();
    assert_eq!(r["role"], "dot");
    assert_eq!(r["fact"]["usage"]["Loop"]["passed"]["local"], 6);
    assert_eq!(r["route"], json!(["bb3[5]", "bb3[6]"]));
    assert!(r["arm"].is_null());
    assert_eq!(
        r["explain"],
        "Rust takes a mutable reference to v for this loop’s iterator."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "argument"));
}

#[test]
fn only_credit_the_return_on_its_own_selected_leg() {
    // longest: _0 = copy _1 at bb3[2], _0 = copy _2 at bb4[2].
    // These are separate deliveries, each before the common return.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_06_longest", true);
    for (local, place, read, leg) in [(1, "x", "bb3[2]", "bb3[0]"), (2, "y", "bb4[2]", "bb4[0]")] {
        let row = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| {
                o["mode"] == "return" && o["transport"]["proof"]["selected"]["local"] == local
            })
            .unwrap();
        let r = &side["records"][row["proof"].as_u64().unwrap() as usize];
        assert_eq!(r["fact"]["source"]["name"], place);
        assert_eq!(r["fact"]["to"], "Return");
        assert_eq!(r["route"], json!([read]));
        assert!(r["arm"].as_str().unwrap().ends_with(leg));
    }
}

#[test]
fn struct_field_dots_state_the_new_type_and_arrows_state_the_transfer() {
    // bb2[0] _1 = User { active: const true, username: move _2,
    // email: move _3, sign_in_count: const 1_u64 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_01_struct_field_read");
    for (index, field, string) in [
        (0, "active", false),
        (1, "username", true),
        (2, "email", true),
        (3, "sign_in_count", false),
    ] {
        let name = format!("user1.{field}");
        let dot = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["fact"]["dest"]["name"] == name)
            .unwrap();
        assert_eq!(dot["role"], "dot");
        assert_eq!(
            dot["fact"]["dest"]["id"],
            json!({"local":1,"projection":[{"field":index}]})
        );
        assert_eq!(
            dot["fact"]["origin"]["Member"],
            json!({"operand":index,"string":string,"copy":!string,"constant":!string})
        );
        if string {
            assert_eq!(dot["explain"], format!("{name} now owns a String."));
            let arrow = rows
                .iter()
                .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == name)
                .unwrap();
            assert_eq!(arrow["role"], "arrow");
            assert_eq!(arrow["fact"]["via"]["Staged"]["operand"], index);
            assert_eq!(arrow["fact"]["via"]["Staged"]["source"]["local"], index + 1);
            assert_eq!(arrow["delivery"], "bb2[0]");
            assert_eq!(
                arrow["brief"],
                format!("Move String::from’s result to {name}.")
            );
        } else {
            assert_eq!(
                dot["explain"],
                format!("{name} now holds a copyable value from a constant.")
            );
        }
    }
    // A separate string goes into the sole field of Some.
    let (_, rows) = render(dir.path(), "c6_04_match_moves_string");
    let payload = rows
        .iter()
        .find(|r| r["fact"]["dest"]["components"][0]["Variant"]["arity"] == 1)
        .unwrap();
    assert_eq!(
        payload["brief"],
        "Move String::from’s result to the Some payload of opt."
    );
}

#[test]
fn nested_payloads_are_proved_by_projection_even_if_the_regions_differ() {
    // _23 = discriminant(_19), Some enters bb19. In bb20 the two
    // reads of (_19 as Some).0 have regions 21/22 and 24/25.
    // _24 copies the former pair's field 0, _25 the latter's field 1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "e2_if_let_split_once");
    for (i, name, read) in [(0, "key", "bb20[1]"), (1, "_value", "bb20[3]")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["dest"]["name"] == name && r["fact"]["callee"] == "split_once")
            .unwrap();
        let part = &r["fact"]["via"]["Payload"];
        assert_eq!(
            part["source"],
            json!({"local":19,"projection":[{"downcast":1},{"field":0},{"field":i}]})
        );
        assert_eq!(part["inner"], json!([i.to_string()]));
        assert_eq!(r["route"], json!(["bb17[2]", "bb18[3]", "bb19[0]", read]));
        assert_eq!(r["label"], "In the Some arm, ");
        for style in ["explain", "brief"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains(&format!("field {i} of the payload")));
        }
    }
}

#[test]
fn post_analysis_elaboration_finds_boxed_closures_and_skips_moved_guards() {
    // kept and local retain drop(_2) for g in normal MIR. In dropped,
    // _12 = move _2 before mem::drop. Its later NLL drop(_2) is gone
    // on the normal path, even though cleanup also mentions _2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "boxed_closure_borrow_1104");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Drop")
        .collect();
    for at in ["bb3[4]", "bb6[8]"] {
        let g = drops
            .iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "g" && r["witness"] == format!("Point(At({at}))")
            })
            .unwrap();
        assert!(g["fact"]["block"].is_number());
        assert_eq!(g["fact"]["flag"], false);
        assert_eq!(g["brief"], "Drop g.");
    }
    assert!(!drops.iter().any(|r| r["fact"]["place"]["name"] == "h"));
}

#[test]
fn folded_refmut_drop_precedes_the_boundary_of_the_static_borrow() {
    // x05 _4 = RefCell::borrow_mut(move _5). c15 borrows _1, calls
    // Deref on _11, then _9 = &(*_10), _8 = RefCell::borrow_mut(move _9).
    // In both the exact drop survives elaboration and precedes its edge.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, name, issue, deref, call, n, at, next) in [
        (
            "x05_refcell_deref_assign",
            "c",
            "bb1[5]",
            None,
            "bb1[6]",
            4,
            "bb4[1]",
            "bb5[0]",
        ),
        (
            "c15_08_rc_refcell",
            "value",
            "bb3[9]",
            Some("bb3[10]"),
            "bb4[2]",
            8,
            "bb7[1]",
            "bb8[0]",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let obligation = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["role"] == "TempDrop")
            .unwrap();
        let r = &rows[obligation["proof"].as_u64().unwrap() as usize];
        let guard = &r["fact"]["guard"];
        assert_eq!(r["role"], "dot");
        assert_eq!(r["witness"], format!("Point(At({at}))"));
        assert_eq!(r["fact"]["place"]["id"]["local"], n);
        assert!(r["fact"]["block"].is_number());
        assert_eq!(guard["input"]["name"], name);
        assert_eq!(guard["issue"], issue);
        assert_eq!(guard["call"], call);
        assert_eq!(guard["deref"], json!(deref));
        assert_eq!(r["explain"], "Rust drops the temporary RefMut guard here.");
        let end = rows
            .iter()
            .find(|e| {
                e["node"] == r["node"]
                    && e["fact"]["kind"] == "End"
                    && e["witness"] == format!("Edge({at}, {next})")
            })
            .unwrap();
        assert!(r["id"].as_u64() < end["id"].as_u64());
    }
}

#[test]
fn an_open_struct_drop_distinguishes_the_skipped_field_from_what_is_dropped() {
    // user2 = User { active: copy (_1.0), username: move (_1.1),
    // email: move _5 }. In normal ElaborateDrops the last drop(_1)
    // becomes drop((_1.2: String)). Only cleanup mentions drop(_1.1).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_04_struct_update", true);
    let records = side["records"].as_array().unwrap();
    let rows = side["obligations"].as_array().unwrap();
    let proof = |projection: &str| {
        let slot = format!("Drop@bb12[1]/_1{projection}");
        let row = rows
            .iter()
            .find(|r| r["stmt"].as_str().is_some_and(|s| s.ends_with(&slot)))
            .unwrap();
        &records[row["proof"].as_u64().unwrap() as usize]
    };
    let root = proof("");
    let email = proof(".2");
    assert_ne!(root["node"], email["node"]);
    assert_eq!(root["fact"]["parts"]["skipped"]["name"], "user1.username");
    assert_eq!(root["fact"]["parts"]["retained"], email["fact"]["place"]);
    assert_eq!(root["fact"]["block"], email["fact"]["block"]);
    assert_eq!(
        root["brief"],
        "Drop initialized fields of user1, skipping user1.username."
    );
    assert_eq!(
        email["explain"],
        "Rust drops the value in user1.email here."
    );
    assert!(!records
        .iter()
        .any(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == "user1.username"));
}

#[test]
fn unwinding_cleanup_is_always_qualified_and_separate_from_normal_destruction() {
    // bb6[0] = std::rt::panic_fmt(move _11) -> bb13. Both NLL and
    // ElaborateDrops keep bb13 (cleanup) drop(_1). bb11 drops _1
    // on a different path. This says nothing about whether a panic
    // occurs or which panic strategy an eventual binary will use.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c9_06_panic_branch", true);
    let drops: Vec<_> = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == "v")
        .collect();
    assert_eq!(drops.len(), 2);
    let r = drops
        .iter()
        .find(|d| d["witness"] == "Point(At(bb13[0]))")
        .unwrap();
    assert_eq!(r["fact"]["cleanup"]["entry"], json!([13, 0]));
    assert_eq!(r["fact"]["exit"], json!([6, 0]));
    assert!(r["fact"]["cleanup"]["runtime_call"].is_number());
    assert_eq!(r["label"], "If the call unwinds, ");
    assert_eq!(
        r["explain"],
        "If the call unwinds, Rust drops v during cleanup."
    );
    assert_eq!(r["brief"], "If the call unwinds, drop v.");
    let normal = drops
        .iter()
        .find(|d| d["witness"] == "Point(At(bb11[8]))")
        .unwrap();
    assert!(normal["fact"]["cleanup"].is_null());
    assert_ne!(r["node"], normal["node"]);
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["stmt"]
            .as_str()
            .is_some_and(|s| s.ends_with("#Drop@bb13[0]~bb13[0]^bb6[0]/_1"))
            && o["proof"] == r["id"]));
}

#[test]
fn a_shared_cleanup_tail_keeps_each_normal_exit_and_its_own_arm() {
    // f: d selects bb4 (x.len() returns via bb5) or bb6 (_0 = 2).
    // Both normal continuations enter bb12 and drop(_6) then drop(_3).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "exit_branch_local_nested");
    for (at, exit, label) in [
        ("bb4[2]", json!([4, 2]), "When d is true, "),
        ("bb6[0]", json!([6, 0]), "When d is false, "),
    ] {
        for (name, point) in [("x", "bb12[1]"), ("t", "bb13[3]")] {
            let d = rows
                .iter()
                .find(|r| {
                    r["fact"]["kind"] == "Drop"
                        && r["fact"]["place"]["name"] == name
                        && r["fact"]["exit"] == exit
                })
                .unwrap();
            assert_eq!(d["label"], label);
            assert_eq!(d["departure"], at);
            assert_eq!(d["witness"], format!("Point(At({point}))"));
            if name == "x" && at == "bb4[2]" {
                let end = rows
                    .iter()
                    .find(|e| e["node"] == d["node"] && e["fact"]["kind"] == "End")
                    .unwrap();
                assert_eq!(end["witness"], "Edge(bb4[2], bb5[0])");
                assert!(end["id"].as_u64() < d["id"].as_u64());
            }
        }
    }
    // f_1525a: _0 = () on both returns. StorageDead(_5) before
    // drop(_2) and StorageDead(_1) after it also share the first dot.
    let (_, rows) = render(dir.path(), "borrow_ends_at_condition_exit_1525");
    for at in ["bb4[1]", "bb6[1]"] {
        assert!(rows.iter().any(|d| d["fact"]["place"]["name"] == "s"
            && d["departure"] == at
            && d["witness"] == "Point(At(bb11[2]))"
            && d["fact"]["kind"] == "Drop"));
    }
}

#[test]
fn nonreturning_loop_call_names_its_own_landing_pad() {
    // third: the no-return call has cleanup bb7 dropping t3 (_4)
    // then bb8 dropping s3 (_1). The pad numbers change in elaboration.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "panic_in_endless_loop_1545");
    for (name, at) in [("t3", "bb7[0]"), ("s3", "bb8[0]")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == name)
            .unwrap();
        assert_eq!(r["witness"], format!("Point(At({at}))"));
        assert_eq!(r["fact"]["exit"], json!([6, 9]));
        assert_eq!(r["fact"]["cleanup"]["entry"], json!([7, 0]));
        assert_eq!(r["brief"], format!("If the call unwinds, drop {name}."));
    }
}

#[test]
fn fixed_point_samples_recurrent_read_and_exclusive_loan() {
    // counter = 0, AddWithOverflow(copy _1, ...), _1 = move (_4.0),
    // bb5 -> bb1. Neither the back edge nor the exit consumes _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_04_loop_break_string");
    let r = rows
        .iter()
        .find(|r| r["fact"]["place"]["name"] == "counter" && r["fact"]["span"]["cyclic"] == true)
        .unwrap();
    assert_eq!(r["window"], "Throughout");
    assert_eq!(r["fact"]["access"], "Read");
    assert_eq!(r["brief"], "counter is readable.");
    // in_branch: _2 = &'?4 mut _1 at bb1[2]. Region 4 includes
    // bb2..=bb6 (back edge bb6 -> bb2) and bb7[0..=15].
    let (_, rows) = render(dir.path(), "loop_break_ref_lender");
    let c = rows
        .iter()
        .find(|r| r["fact"]["place"]["name"] == "c" && r["fact"]["span"]["cyclic"] == true)
        .unwrap();
    assert_eq!(c["window"], "Throughout");
    assert_eq!(c["fact"]["access"], "ExclusiveLoan");
    assert_eq!(c["brief"], "No direct access to c.");
    assert!(c["witness"]
        .as_str()
        .unwrap()
        .contains("AfterNormal(bb1[2]), to: [Before(bb7[7])]"));
}

#[test]
fn a_drawn_leg_requires_a_real_stop_before_the_competing_boundary() {
    // y (_3) is initialized before the outer loop. On bb2 -> bb3
    // the shared borrow at bb3[3] does not prevent reading y. Going
    // around through bb9 and entering again is a different visit.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "basic_while");
    let y =
        rows.iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "y"
                    && r["witness"].as_str().unwrap().starts_with(
                        "DrawnSpan { from: OnEdge(bb2[4], bb3[0]), to: [Before(bb8[3])]",
                    )
            })
            .unwrap();
    assert_eq!(y["fact"]["span"]["filtered"], true);
    assert_eq!(y["brief"], "y is readable.");
    // two_breaks: _12 = move _2 at bb5[4]. This path and the
    // still-initialized bb8 path meet at bb10. No unconditional
    // permission on a stroke ending at that merge.
    let (_, rows) = render(dir.path(), "loop_break_after_move");
    assert!(!rows.iter().any(|r| r["fact"]["place"]["name"] == "w"
        && r["fact"]["access"] == "Read"
        && r["witness"]
            .as_str()
            .unwrap()
            .contains("to: [Before(bb10[0])]")));
}

#[test]
fn folded_alternatives_share_the_replacement_without_a_shared_source() {
    // assign_if: bb4[1] moves _2, bb6[1] moves _3. Both go through
    // bb8 to drop(_4) at bb9[3]. Normal successor bb10[0] writes
    // _4 = move _13. No transfer from either arm is unconditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "destructuring_assign_branches_1253");
    let drop = rows
        .iter()
        .find(|r| {
            r["fact"]["place"]["name"] == "x"
                && r["fact"]["replacement"] == "bb10[0]"
                && r["witness"] == "Point(At(bb9[3]))"
        })
        .unwrap();
    let group: Vec<_> = rows.iter().filter(|r| r["node"] == drop["node"]).collect();
    assert_eq!(group.len(), 2);
    assert_eq!(
        group[0]["explain"],
        "Rust drops the old value in x before replacing it."
    );
    assert_eq!(group[1]["witness"], "Point(At(bb10[0]))");
    assert_eq!(group[1]["fact"]["kind"], "Store");
    assert_eq!(group[1]["fact"]["dest"]["id"]["local"], 4);
    for r in group {
        assert!(r["arm"].is_null());
        for at in ["bb4[1]", "bb6[1]"] {
            assert!(r["context"].as_str().unwrap().contains(at));
        }
    }
}

#[test]
fn moving_through_a_box_keeps_its_destructor_and_only_live_field_drops() {
    // bb6[3] drop(_1) elaborates to a pointee field drop through
    // _11 and <Box<P> as Drop>::drop on &mut _1. Field 0 moved.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "box_field_move");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["witness"] == "Point(At(bb6[3]))" && r["fact"]["kind"] == "Drop")
        .collect();
    assert_eq!(drops.len(), 2);
    let root = drops
        .iter()
        .find(|r| r["fact"]["decision"] == "BoxDestructor")
        .unwrap();
    assert_eq!(root["explain"], "Rust runs the Box destructor for b here.");
    let tag = drops
        .iter()
        .find(|r| r["fact"]["box_pointer"].is_number())
        .unwrap();
    assert_ne!(tag["node"], root["node"]);
    assert_eq!(
        tag["fact"]["place"]["id"],
        json!({"local":1,"projection":["deref",{"field":1}]})
    );
    assert_eq!(tag["explain"], "Rust drops the value in (*b).tag here.");
    // Without the second String field there's just the Box drop.
    let (_, rows) = render(dir.path(), "box_field_move_all");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["witness"] == "Point(At(bb4[3]))" && r["fact"]["kind"] == "Drop")
        .collect();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0]["fact"]["decision"], "BoxDestructor");
}

#[test]
fn a_conditionally_moved_box_field_keeps_its_own_drop_flag() {
    // At bb9[2] the elaboration switches on _9. True drops
    // ((*_14).0), then both paths drop ((*_14).1) before Box::drop.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "box_field_move_branch");
    for (name, guarded) in [("(*b).name", true), ("(*b).tag", false), ("b", false)] {
        let r = rows
            .iter()
            .find(|r| {
                r["witness"] == "Point(At(bb9[2]))"
                    && r["fact"]["kind"] == "Drop"
                    && r["fact"]["place"]["name"] == name
            })
            .unwrap();
        assert_eq!(r["fact"]["flag"], guarded);
        assert_eq!(r["fact"]["decision"] == "BoxDestructor", name == "b");
    }
}

#[test]
fn replacement_through_a_pointer_requires_the_old_pointee_drop() {
    // str_ref: drop((*_1)) -> bb2, (*_1) = move _2. The owner of
    // the old String is the referent, never the reference itself.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "anonymous_deref");
    let r = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb2[0]" && r["witness"] == "Point(At(bb1[0]))")
        .unwrap();
    assert_eq!(
        r["explain"],
        "Rust drops the old value in *s before replacing it."
    );
    assert_eq!(
        r["fact"]["place"]["id"],
        json!({"local":1,"projection":["deref"]})
    );
    // drop((*_1)) -> bb4, (*_1) = move _4. The later assignment
    // (*_8) = move _14 has no drop after _11 = move ((*_8).0).
    let (_, rows) = render(dir.path(), "box_deref_write_1345");
    let b = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb4[0]" && r["witness"] == "Point(At(bb3[3]))")
        .unwrap();
    assert_eq!(
        b["explain"],
        "Rust drops the old value in *b before replacing it."
    );
    assert!(!rows
        .iter()
        .any(|r| r["witness"] == "Point(At(bb17[4]))" && r["fact"]["kind"] == "Drop"));
}

#[test]
fn a_nested_break_keeps_the_sibling_drop_on_its_own_dot() {
    // nested: _2 = move ((_4.0).0) at bb10[0]. At bb10[2]
    // drop(_4) keeps ((_4.0).1) and _4.1. The false arm drops _4.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "break_field_out_1280");
    let at =
        |r: &&Value| r["witness"] == "Point(At(bb10[2]))" && r["fact"]["exit"] == json!([10, 0]);
    let root = rows
        .iter()
        .filter(at)
        .find(|r| r["fact"]["place"]["name"] == "o")
        .unwrap();
    assert_eq!(root["fact"]["parts"]["skipped"]["name"], "o.inner.first");
    let tag = rows
        .iter()
        .filter(at)
        .find(|r| r["fact"]["place"]["name"] == "o.inner.tag")
        .unwrap();
    assert_eq!(root["fact"]["parts"]["retained"], tag["fact"]["place"]);
    assert_ne!(root["node"], tag["node"]);
    assert_eq!(
        tag["fact"]["place"]["id"],
        json!({"local":4,"projection":[{"field":0},{"field":1}]})
    );
    assert_eq!(
        tag["explain"],
        "When c is true, Rust drops the value in o.inner.tag here."
    );
}

#[test]
fn an_open_drop_guard_does_not_guard_its_sibling() {
    // field: switchInt(copy _11) bypasses drop((_2.0)), then both
    // normal routes drop ((_2.1)). The parent has no direct drop.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "block_break_skips_move_1286");
    let find = |name: &str| {
        rows.iter()
            .find(|r| r["fact"]["place"]["name"] == name && r["witness"] == "Point(At(bb8[3]))")
            .unwrap()
    };
    let root = find("p");
    assert_eq!(root["brief"], "Drop only the initialized parts of p.");
    assert_eq!(
        root["fact"]["field_flag"],
        find("p.name")["fact"]["place"]["id"]
    );
    assert_ne!(root["node"], find("p.name")["node"]);
    assert_eq!(find("p.name")["fact"]["flag"], true);
    assert_eq!(find("p.bio")["fact"]["flag"], false);
}

#[test]
fn a_temporary_constructor_keeps_the_ignored_field_drop() {
    // ignore_second: bb2[3] moves _4.0 out of W2. bb2[4] drop(_4)
    // elaborates to drop((_4.1)) alone.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "ctor_let_950");
    let d = rows
        .iter()
        .find(|r| r["fact"]["temporary"] == true && r["witness"] == "Point(At(bb2[4]))")
        .unwrap();
    assert_eq!(
        d["fact"]["parts"]["skipped"]["id"],
        json!({"local":4,"projection":[{"field":0}]})
    );
    assert_eq!(
        d["fact"]["parts"]["retained"]["id"],
        json!({"local":4,"projection":[{"field":1}]})
    );
    assert_eq!(
        d["brief"],
        "Drop initialized fields, skipping field 0 of this temporary."
    );
}

#[test]
fn an_enum_payload_needs_a_variant_test_and_its_own_drop_flag() {
    // guarded_match: the first arm moves ((_1 as Some).0).
    // bb18[1] drop(_1) elaborates to _19 = discriminant(_1).
    // The Some route tests _17 before dropping ((_1 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_join_boundaries_1966");
    let ds: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["fact"]["kind"] == "Drop"
                && r["witness"] == "Point(At(bb18[1]))"
                && r["fact"]["variant"]["variant"] == "Some"
        })
        .collect();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0]["node"], ds[1]["node"]);
    assert!(ds[0]["order"][2].as_u64() < ds[1]["order"][2].as_u64());
    assert_eq!(
        ds[0]["explain"],
        "Rust checks the variant of input to decide what to drop."
    );
    assert_eq!(
        ds[1]["fact"]["place"]["id"],
        json!({"local":1,"projection":[{"downcast":1},{"field":0}]})
    );
    assert_eq!(ds[1]["fact"]["flag"], true);
    assert_eq!(
        ds[1]["brief"],
        "Drop the Some payload of input if its flag is set."
    );
}

#[test]
fn an_unnamed_owned_argument_still_has_a_drop() {
    // take(_1: String) has no debug binding and no read. Both
    // borrowck and elaborated MIR retain drop(_1) after _0 = ().
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "nested_sibling_exit_1876");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Drop"
                && r["fact"]["place"]["name"] == "parameter 1"
                && r["witness"] == "Point(At(bb0[1]))"
        })
        .unwrap();
    assert!(r["fact"]["block"].is_number());
    assert_eq!(r["fact"]["place"]["id"], json!({"local":1,"projection":[]}));
    assert_eq!(r["explain"], "Rust drops the value in parameter 1 here.");
}

#[test]
fn a_folded_operand_cannot_authorize_a_sibling_exit() {
    // same_row: bb1[3] transfers the operand to drop and returns to
    // bb2[0]. bb2[2] then leaves via bb4[1] drop(_2). The false
    // edge goes straight to bb3[0], never crossing the call.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "drop_exit_sites_1904");
    let d = rows
        .iter()
        .find(|r| {
            r["fact"]["place"]["name"] == "p"
                && r["witness"] == "Point(At(bb4[1]))"
                && r["fact"]["exit"] == json!([2, 2])
                && r["fact"]["field_flag"]["local"] == 2
        })
        .unwrap();
    assert_eq!(d["label"], "When c is true, ");
    assert!(d["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb1[3], bb2[0])"));
    assert!(!rows.iter().any(|r| r["fact"]["exit"] == json!([3, 0])
        && r["body"] == d["body"]
        && r["context"]
            .as_str()
            .unwrap()
            .contains("OnEdge(bb1[3], bb2[0])")));
}

#[test]
fn nested_options_keep_a_runtime_field_witness_on_both_arms() {
    // parts: drop(_1) in bb1 and bb7 both keep drop((_1.1)) after
    // elaboration. Only the Some route moves out of ((_1.0 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "let_else_exit_drops_906");
    for (arm, witness) in [("None", "Point(At(bb1[1]))"), ("Some", "Point(At(bb7[1]))")] {
        let d = rows
            .iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "p"
                    && r["witness"] == witness
                    && r["fact"]["decision"] == "Fields"
            })
            .unwrap();
        assert_eq!(d["label"], format!("In the {arm} arm, "));
        assert_eq!(
            d["fact"]["retained"],
            json!({"local":1,"projection":[{"field":1}]})
        );
        assert!(d["fact"]["block"].is_number());
    }
    // _4 = P { a: move _5, b: move _6 }. Even on the None path
    // this unnamed scrutinee retains a drop of (_4.1: String).
    let (_, rows) = render(dir.path(), "scrutinee_literal_temps_954");
    let t = rows
        .iter()
        .find(|r| r["fact"]["temporary"] == true && r["witness"] == "Point(At(bb11[0]))")
        .unwrap();
    assert_eq!(
        t["fact"]["retained"],
        json!({"local":4,"projection":[{"field":1}]})
    );
    assert!(t["fact"]["block"].is_number());
}

#[test]
fn the_last_direct_read_of_a_repointed_binding_needs_no_unique_origin() {
    // _2 initially borrows (*_1)[_3]. bb11[5] repoints it from _22.
    // bb8[7] reads it during the loop. bb9[7] _0 = &(*_2), followed
    // by StorageDead(_2), is a separate final direct read.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_01_largest_generic");
    let uses: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "LastUse" && r["fact"]["holder"]["name"] == "largest")
        .collect();
    assert_eq!(uses.len(), 1);
    let r = uses[0];
    assert_eq!(r["role"], "dot");
    assert_eq!(r["witness"], "Point(At(bb9[7]))");
    assert_eq!(r["fact"]["definition"], "current");
    assert_eq!(
        r["brief"],
        "When next returns None, last direct use of largest."
    );
    assert!(rows.iter().any(|x| x["role"] == "arrow"
        && x["body"] == r["body"]
        && x["witness"] == r["witness"]
        && x["fact"]["kind"] == "Borrow"
        && x["fact"]["to"] == "Return"));
}

#[test]
fn two_reborrows_of_one_rc_keep_the_correct_consumers_and_arguments() {
    // _4 = &_1, _3 = &(*_4), Clone::clone(move _3). Then
    // _12 = &_1, _11 = &(*_12), Rc::strong_count(move _11).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_05_rc_strong_count");
    for (consumer, src, read, call, passed) in [
        ("clone", "bb1[4]", "bb1[5]", "bb1[6]", 3),
        ("Rc::strong_count", "bb2[11]", "bb2[12]", "bb2[13]", 11),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["loan"]["issue"] == src && r["fact"]["kind"] == "Borrow")
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["route"], json!([src, read, call]));
        assert_eq!(r["fact"]["usage"]["Argument"]["passed"]["local"], passed);
        assert_eq!(
            r["explain"],
            format!("Parameter 1 of {consumer} receives a shared reborrow of &a.")
        );
        assert!(!rows.iter().any(|x| x["role"] == "dot"
            && x["fact"]["loan"]["issue"] == src
            && x["fact"]["kind"] == "Borrow"));
    }
}

#[test]
fn refcell_guard_kinds_are_distinct_from_the_shared_input_loan() {
    // _10 = &_1, _9 = RefCell::borrow_mut(move _10). Later
    // _21 = &_1, _20 = RefCell::borrow(move _21). Both holders
    // expire on the normal edges out of the respective drops.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_07_refcell_borrow_mut");
    for (kind, call, local, drop, ret) in [
        ("RefMut", "bb4[9]", 9, "bb7[1]", "bb8[0]"),
        ("Ref", "bb8[15]", 20, "bb14[2]", "bb15[0]"),
    ] {
        let d = rows
            .iter()
            .find(|r| {
                r["fact"]["guard"]["call"] == call && r["witness"] == format!("Point(At({drop}))")
            })
            .unwrap();
        let end = rows
            .iter()
            .find(|r| {
                r["fact"]["guard_end"]["local"]["local"] == local
                    && r["witness"] == format!("Edge({drop}, {ret})")
            })
            .unwrap();
        assert_ne!(d["node"], end["node"]);
        assert_eq!(end["fact"]["guard_end"]["block"], d["fact"]["block"]);
        assert_eq!(end["fact"]["loan"]["kind"], "Shared");
        assert_eq!(d["brief"], format!("Drop the {kind} guard."));
        assert_eq!(
            end["brief"],
            format!("End shared borrow of c at the {kind} drop.")
        );
    }
}

#[test]
fn two_slices_name_their_distinct_recipients_at_index() {
    // bb1[7] _3 = index(move _4, move _5), _2 = &(*_3).
    // bb2[10] _7 = index(move _8, move _9), _6 = &(*_7).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_08_string_slices");
    for (issue, call, store, dest, name) in [
        ("bb1[4]", "bb1[7]", "bb2[2]", 2, "hello"),
        ("bb2[7]", "bb2[10]", "bb3[2]", 6, "world"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["route"], json!([issue, call]));
        let index = &r["fact"]["usage"]["Index"];
        assert_eq!(index["recipient"]["id"]["local"], dest);
        assert_eq!(index["selection"]["store"], store);
        assert_eq!(
            r["explain"],
            format!("For {name}, parameter 1 of index receives a shared reference to s.")
        );
    }
}

#[test]
fn a_slice_passed_through_two_reborrows_reaches_first_word() {
    // _6 = &_1, _5 = index(move _6, move _7),
    // _4 = &(*_5), _3 = &(*_4), _2 = first_word(move _3).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_09_first_word_str");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Relay" && r["fact"]["receiver"] == "first_word")
        .unwrap();
    assert_eq!(r["role"], "call");
    assert_eq!(
        r["route"],
        json!(["bb1[6]", "bb1[9]", "bb2[2]", "bb2[3]", "bb2[4]"])
    );
    assert_eq!(r["witness"], "Edge(bb1[9], bb2[0])");
    assert_eq!(r["fact"]["passed"]["local"], 3);
    assert_eq!(r["fact"]["mode"]["Reborrow"]["kind"], "Shared");
    assert_eq!(
        r["brief"],
        "Reborrow index’s result for my_string as argument 1 to first_word."
    );
}

#[test]
fn a_chained_receiver_only_names_the_input_that_went_to_parameter_one() {
    // shoes_in_size: _4 = into_iter(move _5), filter(move _4, move _6).
    // get(move _9, move _10) passes _8 to copied. Option<&i32> is Copy
    // despite the use of MIR Move. entry(move _18, move _19) returns
    // a non-Copy Entry in _17, then or_insert(move _17, const 0_i32).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, callee, source, local, how, consumer, edge) in [
        (
            "c13_07_into_iter_filter",
            "into_iter",
            "shoes",
            4,
            "Move",
            "filter",
            "Edge(bb0[4], bb1[0])",
        ),
        (
            "c8_12_hashmap_insert_get",
            "get",
            "scores",
            8,
            "ByValue",
            "copied",
            "Edge(bb4[10], bb5[0])",
        ),
        (
            "c8_14_hashmap_entry",
            "entry",
            "map",
            17,
            "Move",
            "or_insert",
            "Edge(bb9[8], bb11[0])",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let rs: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "Relay" && r["fact"]["callee"] == callee)
            .collect();
        assert_eq!(rs.len(), 1);
        let r = rs[0];
        assert_eq!(r["witness"], edge);
        assert_eq!(r["fact"]["passed"]["local"], local);
        assert_eq!(r["fact"]["mode"]["Method"]["how"], how);
        assert_eq!(r["fact"]["mode"]["Method"]["source"]["name"], source);
        assert_eq!(r["fact"]["receiver"], consumer);
        assert_eq!(r["fact"]["argument"], 1);
        let verb = if how == "Move" { "moves" } else { "goes" };
        assert!(r["explain"].as_str().unwrap().contains(&format!(
            "{callee} result for {source} {verb} to parameter 1 of {consumer}."
        )));
    }
}

#[test]
fn a_collective_constant_claim_requires_every_aggregate_operand() {
    // bb0[1]: _1 = [const 1_i32, ..., const 5_i32] and
    // _1 = IpAddr::V4(const 127_u8, const 0_u8, const 0_u8, const 1_u8).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, place, n, product) in [
        ("c4_11_array_slice", "a", 5, "an array"),
        ("c6_01_enum_data", "home", 4, "the V4 variant"),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["fact"]["dest"]["name"] == place)
            .unwrap();
        assert_eq!(r["witness"], "Point(At(bb0[1]))");
        assert_eq!(r["fact"]["origin"]["Aggregate"]["arity"], n);
        assert_eq!(r["fact"]["origin"]["Aggregate"]["constants"], true);
        assert_eq!(
            r["brief"],
            format!("Build {product} in {place} from {n} copyable constants.")
        );
        let hits: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
            .collect();
        assert_eq!(hits.len(), n);
        for i in 0..n {
            let o = hits.iter().find(|o| o["operand_member"] == i).unwrap();
            let p = &o["transport"]["proof"];
            assert_eq!(p["operand"], i);
            assert_eq!(p["read"], "bb0[1]");
            assert!(p["source"].is_null());
        }
    }
    // List::Cons(const 1_i32, move _2) has only one constant.
    let (_, side) = render_with_census(dir.path(), "c15_02_cons_list", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["witness"] == "Point(At(bb3[1]))")
        .unwrap();
    assert_eq!(r["fact"]["origin"]["Aggregate"]["constants"], false);
    assert_eq!(
        r["explain"],
        "list now holds the Cons variant with 2 fields."
    );
    assert!(!side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"]));
}

#[test]
fn the_closure_and_its_counter_are_built_by_distinct_assignments() {
    // _1 = const 0_i32. _2 = {closure@...} { count: move _3 }
    // captures the reference in _3, not a copy of the counter.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_03_fnmut_counter");
    for (cut, text, origin) in [
        ("bb0[1]", "Set count from a copyable constant.", "Scalar"),
        ("bb0[6]", "Store a closure in inc.", "Closure"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["witness"] == format!("Point(At({cut}))"))
            .unwrap();
        assert_eq!(r["brief"], text);
        assert_eq!(r["fact"]["origin"], origin);
    }
}

#[test]
fn constant_member_and_copied_member_are_different_events() {
    // _1 = User { active: const true, ... }, then
    // _4 = User { active: copy (_1.0: bool), ... }.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_04_struct_update", true);
    for (root, constant) in [(1, true), (4, false)] {
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Store"
                    && r["fact"]["dest"]["id"] == json!({"local":root,"projection":[{"field":0}]})
            })
            .unwrap();
        assert_eq!(r["fact"]["origin"]["Member"]["constant"], constant);
        assert_eq!(r["brief"].as_str().unwrap().contains("constant"), constant);
        let n = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
            .count();
        assert_eq!(n, usize::from(constant));
    }
}

#[test]
fn nested_results_distinguish_the_drawn_call_from_its_own_input() {
    // _2 = add(1, 2) -> bb1, _1 = add(move _2, 3) -> bb2.
    // _2 = shout(move _3) -> bb2, _1 = shout(move _2) -> bb3.
    // _5 = map(move _6, move _10) -> bb6, _4 = collect(move _5) -> bb7.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, source, name, inner, outer, slot, how, words) in [
        (
            "x13_nested_same_fn_call",
            "add",
            "x",
            "bb0[2]",
            "bb1[0]",
            2,
            "ByValue",
            "another add result passed to parameter 1",
        ),
        (
            "x14_nested_string_fn",
            "shout",
            "s",
            "bb1[0]",
            "bb2[1]",
            2,
            "Move",
            "another shout result moved into parameter 1",
        ),
        (
            "c13_06_iter_map_collect",
            "map",
            "v2",
            "bb5[3]",
            "bb6[2]",
            5,
            "Move",
            "map’s result moved into parameter 1",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == name)
            .unwrap();
        assert!(r["witness"]
            .as_str()
            .unwrap()
            .starts_with(&format!("Edge({outer},")));
        let input = &r["fact"]["via"]["WithInputs"];
        assert_eq!(input["producer"], source);
        assert_eq!(input["first"]["call"], inner);
        assert_eq!(input["first"]["temporary"]["local"], slot);
        assert_eq!(input["how"], how);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with(&format!("{words}.")));
        let hits: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Result" && o["proof"] == r["id"])
            .collect();
        assert_eq!(hits.len(), 2);
        for (member, at) in [outer, inner].iter().enumerate() {
            let o = hits.iter().find(|o| o["member"] == member).unwrap();
            assert!(o["stmt"].as_str().unwrap().contains(&format!("@{at}~")));
        }
    }
}

#[test]
fn two_unnamed_argument_temporaries_have_separate_result_edges() {
    // bb0[2] _2 = String::from, bb1[1] _3 = String::from,
    // bb2[0] _1 = build_user(move _2, move _3).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_03_build_user_shorthand", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["callee"] == "build_user")
        .unwrap();
    let inputs = &r["fact"]["via"]["WithInputs"];
    for (key, slot, local, call) in [("first", 1, 2, "bb0[2]"), ("second", 2, 3, "bb1[1]")] {
        assert_eq!(inputs[key]["argument"], slot);
        assert_eq!(inputs[key]["temporary"]["local"], local);
        assert_eq!(inputs[key]["call"], call);
    }
    assert_eq!(r["witness"], "Edge(bb2[0], bb3[0])");
    assert_eq!(r["explain"],"u receives build_user’s return value, with separate String::from results moved into parameters 1 and 2.");
    assert_eq!(
        side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Result" && o["proof"] == r["id"])
            .count(),
        3
    );
}

#[test]
fn only_a_proved_vec_list_can_name_all_constant_inputs() {
    // bb1[0] (*_3).1.0.0 = [five i32 constants], _2 = move _3.
    // bb2[1] _1 = box_assume_init_into_vec_unsafe(move _2) -> bb3.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c8_07_vec_index_copy", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["origin"]["Vector"].is_object())
        .unwrap();
    let list = &r["fact"]["origin"]["Vector"]["list"];
    assert_eq!(r["route"], json!(["bb1[0]", "bb1[1]", "bb2[1]"]));
    assert_eq!(
        list["array"],
        json!({"local":3,"projection":["deref",{"field":1},{"field":0},{"field":0}]})
    );
    assert_eq!(list["boxed"], json!({"local":2,"projection":[]}));
    assert_eq!(list["arity"], 5);
    assert_eq!(
        r["explain"],
        "v gets a vector from vec! with 5 elements initialized from copyable constants."
    );
    let rows = side["obligations"].as_array().unwrap();
    for i in 0..5 {
        let o = rows
            .iter()
            .find(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["operand_member"] == i)
            .unwrap();
        let input = &o["transport"]["proof"];
        assert_eq!(input["read"], "bb1[0]");
        assert_eq!(input["final_at"], "bb2[1]");
        assert_eq!(input["destination_component"], json!([{"Array":i}]));
    }
    // empty: bb0[3] std::vec::from_elem(move _3, const 0_usize)
    // uses one non-Copy operand and a count. It has no array write.
    let (_, rs) = render(dir.path(), "move_evaluation_review");
    let repeat = rs
        .iter()
        .find(|r| {
            r["fact"]["origin"]["Vector"].is_object()
                && r["witness"] == "Point(AfterNormal(bb0[3]))"
        })
        .unwrap();
    assert!(repeat["fact"]["origin"]["Vector"]["list"].is_null());
    assert!(!repeat["brief"].as_str().unwrap().contains("constant"));
}

#[test]
fn the_common_question_dot_can_contrast_both_checked_outcomes() {
    // At the direct parameter read issue '?3 (closure '?4), retained
    // through bb6[2] after taking Continue. It ends between bb7[1]
    // and bb7[2] on the Break leg. bb5's other edge is imaginary.
    let dir = tempfile::tempdir().unwrap();
    for (file, parameter, region, slot) in [
        ("c9_04_question_option", 1, 3, 1),
        ("shapes/v13_s42_question_closure_option", 2, 4, 3),
    ] {
        let (_, side) = render_with_census(dir.path(), file, true);
        let rs = side["records"].as_array().unwrap();
        let fork: Vec<_> = rs
            .iter()
            .filter(|r| r["fact"]["boundary"]["ThroughTry"].is_object())
            .collect();
        assert_eq!(fork.len(), 1);
        let r = fork[0];
        let d = &r["fact"]["boundary"]["ThroughTry"];
        assert_eq!(
            d["reborrow"]["source"]["id"],
            json!({"local":parameter,"projection":["deref"]})
        );
        assert_eq!(d["reborrow"]["region"], region);
        assert_eq!(d["slot"], slot);
        assert_eq!(d["split"], "bb3[3]");
        assert_eq!(d["continued"], "bb6[2]");
        assert_eq!(d["end"], "bb7[1]");
        assert_eq!(d["after"], "bb7[2]");
        assert_eq!(r["witness"], "Edge(bb0[6], bb0[7])");
        assert!(r["arm"].is_null());
        assert!(rs
            .iter()
            .all(|s| s["node"] != r["node"] || s["fact"]["kind"] != "End"));
        assert_eq!(
            r["brief"],
            "Last direct use of v (reborrow ends on ? failure and continues on success)."
        );
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .contains("ends here if ? fails and continues on success"));
        let residual: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| {
                o["role"] == "BorrowEnd"
                    && o["proof"] == r["id"]
                    && o["stmt"].as_str().unwrap().contains("bb7[1]~bb7[2]")
            })
            .collect();
        assert_eq!(residual.len(), 2);
        assert!(residual
            .iter()
            .any(|o| o["member"] == 1 && o["stmt"].as_str().unwrap().ends_with(":caller")));
        assert!(residual.iter().any(|o| o["member"] == 2
            && o["stmt"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/loan{slot}"))));
    }
}

#[test]
fn a_two_phase_activation_can_distinguish_two_constant_operands() {
    // _3 = &mut _1, Vec::push(move _3, const 5_i32). Later
    // _5 = &mut _1, Vec::push(move _5, const 6_i32).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_01_vec_new_push");
    for (issue, at, by, number) in [("bb1[3]", "bb1[4]", 3, 5), ("bb2[4]", "bb2[5]", 5, 6)] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Activate" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert!(r["witness"]
            .as_str()
            .unwrap()
            .starts_with(&format!("Edge({at},")));
        assert_eq!(
            r["fact"]["method"],
            json!({"method":"push","constant":number,"receiver":{"local":by,"projection":[]}})
        );
        assert_eq!(
            r["brief"],
            format!("Activate mutable borrow of v at push({number}).")
        );
    }
    // push(move _4, move _5) takes a String through a second local.
    let (_, rows) = render(dir.path(), "c8_06_vec_push_string");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Activate")
        .unwrap();
    assert!(r["fact"]["method"]["constant"].is_null());
    assert_eq!(r["brief"], "Activate mutable borrow of v at push.");
}

#[test]
fn a_reassignment_after_a_move_has_no_old_string_to_destroy() {
    // _3 = move _1 at bb1[3], followed by takes(move _3).
    // Drop elaboration removes bb3[0]'s drop(_1). The next
    // initialized value of _1 comes from _4 at bb4[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_12_move_then_reassign");
    let arrow = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["delivery"] == "bb4[0]")
        .unwrap();
    assert_eq!(
        arrow["fact"]["via"]["Staged"]["assignment"]["Restored"]["moved"],
        "bb1[3]"
    );
    assert_eq!(
        arrow["brief"],
        "Reinitialize s by moving String::from’s result."
    );
    let dot = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["delivery"] == "bb4[0]")
        .unwrap();
    assert_eq!(dot["explain"], "s owns a String again after the move.");
    assert!(!rows.iter().any(|r| r["body"] == dot["body"]
        && r["witness"] == "Point(At(bb3[0]))"
        && r["fact"]["kind"] == "Drop"));
}

#[test]
fn replacing_a_field_requires_its_elaborated_destructor() {
    // drop((_1.1: String)) -> bb6 survives. The next write
    // (_1.1: String) = move _4 replaces that field alone.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_02_struct_field_assign");
    let case = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["delivery"] == "bb6[0]")
        .unwrap();
    let proof = &case["fact"]["via"]["Staged"]["assignment"]["Replaced"];
    assert_eq!(proof["drop"], "bb5[0]");
    assert_eq!(
        case["explain"],
        "The replacement String returned by String::from moves to user1.email."
    );
    let drop = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb6[0]")
        .unwrap();
    assert_eq!(drop["fact"]["block"], proof["block"]);
    let dot = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["delivery"] == "bb6[0]")
        .unwrap();
    assert_eq!(
        dot["fact"]["origin"]["StringAgain"]["assignment"]["Replaced"],
        *proof
    );
    assert_eq!(dot["node"], drop["node"]);
    assert_eq!(dot["brief"], "Store the replacement String in user1.email.");
}

#[test]
fn folded_stores_keep_every_retained_intervening_drop_in_order() {
    // #1620 drops _1 before each overwrite, at bb2[0] and bb6[0].
    // #1645 moves _1 to drop first. Only bb7[0] drops a prior
    // String during reassignment. The first replacement slot is empty.
    let dir = tempfile::tempdir().unwrap();
    for (file, witnesses) in [
        (
            "known_bugs/1620_one_line_reassigns",
            vec![
                "Point(AfterNormal(bb0[1]))",
                "Point(At(bb2[0]))",
                "Point(At(bb3[0]))",
                "Point(At(bb6[0]))",
                "Point(At(bb7[0]))",
            ],
        ),
        (
            "known_bugs/1645_move_then_two_reassigns",
            vec![
                "Point(At(bb4[0]))",
                "Point(At(bb7[0]))",
                "Point(At(bb8[0]))",
            ],
        ),
    ] {
        let (_, rows) = render(dir.path(), file);
        let g: Vec<_> = rows
            .iter()
            .filter(|r| r["mark"].as_str().unwrap().starts_with("s@L7:dot:"))
            .collect();
        assert_eq!(g.len(), witnesses.len());
        for (i, (row, witness)) in g.iter().zip(witnesses).enumerate() {
            assert_eq!(row["node"], g[0]["node"]);
            assert_eq!(row["witness"], witness);
            assert_eq!(
                row["fact"]["kind"],
                if i % 2 == 0 { "Store" } else { "Drop" }
            );
            if i % 2 == 1 {
                assert_eq!(row["fact"]["flag"], false);
                assert_eq!(row["fact"]["replacement"], g[i + 1]["delivery"]);
            }
        }
    }
}

#[test]
fn a_method_on_either_arm_requires_both_reservations_and_returns() {
    // switchInt(move _5) goes to bb7 or bb4. The two borrows
    // of _1 are bw46 and bw1. push uses _14, push_str uses _9.
    // bb4[7] reborrows *_3 only on the latter path.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "shapes/cr_p27_big15", true);
    let group = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["both"]["split"] == "bb3[2]")
        .collect::<Vec<_>>();
    assert_eq!(group.len(), 3);
    assert_eq!(group[0]["label"], "In either arm, ");
    assert_eq!(
        group[0]["witness"],
        "Union([Point(At(bb7[3])), Point(At(bb4[3]))])"
    );
    assert_eq!(
        group[1]["explain"],
        "The mutable borrow of acc becomes active at push or push_str."
    );
    assert_eq!(
        group[2]["brief"],
        "End mutable borrow of acc on method return."
    );
    assert_eq!(
        group[2]["witness"],
        "Union([Edge(bb7[4], bb8[0]), Edge(bb5[2], bb6[0])])"
    );
    for (r, kind) in group.iter().zip(["Reserve", "Activate", "End"]) {
        assert_eq!(r["node"], group[0]["node"]);
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["fact"]["loan"]["index"], 46);
        assert_eq!(r["both"]["second"]["index"], 1);
    }
    let obligations = side["obligations"].as_array().unwrap();
    for (id, first, second) in [
        (
            &group[0]["id"],
            "Borrow@bb7[3]/loan46",
            "Borrow@bb4[3]/loan1",
        ),
        (
            &group[2]["id"],
            "BorrowEnd@bb7[4]~bb8[0]/loan46",
            "BorrowEnd@bb5[2]~bb6[0]/loan1",
        ),
    ] {
        let rows = obligations
            .iter()
            .filter(|o| &o["proof"] == id)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        for (i, name) in [first, second].iter().enumerate() {
            assert!(rows
                .iter()
                .any(|o| o["member"] == i && o["stmt"] == format!("3#{name}")));
        }
    }
}

#[test]
fn guard_input_keeps_its_outer_arm_and_each_exit_has_its_own_cut() {
    // '?4 = {bb8[1..=7], bb9[0..=2], bb10[0..=3]}. The move out
    // of (_1 as Some).0 is bb10[5]. The other successor is bb11.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "crfix2_guard_payload_len");
    let group = rows
        .iter()
        .filter(|r| r["approach"] == "bb9[2] -> bb10[0]")
        .collect::<Vec<_>>();
    assert_eq!(group.len(), 3);
    assert_eq!(group[0]["witness"], "Point(At(bb8[1]))");
    assert_eq!(group[0]["label"], "In the Some arm, ");
    assert_eq!(group[1]["witness"], "Edge(bb10[3], bb10[4])");
    assert_eq!(group[2]["witness"], "Point(At(bb10[5]))");
    for (i, k) in ["Borrow", "End", "Move"].iter().enumerate() {
        assert_eq!(group[i]["fact"]["kind"], *k);
        assert_eq!(group[i]["node"], group[0]["node"]);
        for style in ["explain", "brief"] {
            assert!(group[i][style]
                .as_str()
                .unwrap()
                .contains("Some payload of o"));
        }
        if i > 0 {
            assert_eq!(group[i]["label"], "When the comparison is true, ");
        }
    }
    let other = rows
        .iter()
        .find(|r| r["fact"]["loan"]["region"] == 4 && r["arm"] == "bb9[2] -> bb11[0]")
        .unwrap();
    assert_ne!(other["node"], group[0]["node"]);
    assert_eq!(other["witness"], "Edge(bb9[2], bb11[0])");
    assert_eq!(other["label"], "When the comparison is false, ");
}

#[test]
fn only_the_comparison_result_survives_storage_dead() {
    // bb6[1] _8 = Gt(move _10, const 3_usize), StorageDead(_10),
    // switchInt(move _8) -> [0: bb8, otherwise: bb7].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "fubatch2_guard_copies_ref_1068");
    let start = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb7[6]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(start["arm"], "bb6[3] -> bb7[0]");
    assert_eq!(start["label"], "When the comparison is true, ");
    assert_eq!(start["cue"]["Comparison"]["definition"], "bb6[1]");
    assert!(start["cue"]["Comparison"]["condition"].is_null());
}

#[test]
fn a_split_without_its_own_lane_needs_both_states() {
    // mut_ref, _5 = &'?6 mut _1. At bb2[14] the discriminant
    // branches to bb5 for None or bb4 for Some. '?6 contains
    // bb4[0] but excludes bb5[0]. Its later points at bb5[3..=4]
    // do not establish an uninterrupted loan through bb5[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_binding_value_1327");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "s3@L25:dot:mutable_reacquire")
        .unwrap();
    assert_eq!(r["fact"]["loan"]["region"], 6);
    assert_eq!(r["witness"], "Edge(bb2[14], bb5[0])");
    assert_eq!(r["contrast"]["other"], "bb4[0]");
    assert_eq!(r["contrast"]["ended"]["Enum"]["value"], "0");
    assert_eq!(r["contrast"]["continues"]["Enum"]["value"], "1");
    assert!(r["arm"].is_null());
    assert_eq!(
        r["explain"],
        "The mutable borrow of s3 ends for None and continues for Some."
    );
    assert_eq!(
        r["brief"],
        "End mutable borrow of s3 for None, keep it for Some."
    );
}

#[test]
fn one_arm_can_have_the_only_direct_read_of_a_reference_parameter() {
    // run, bb4[4] switches on a copy of _2 (c). bb5 doesn't
    // read _1. bb6[4] is _11 = &'?13 (*_1), its first direct use.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "param_pushed_into_vec_in_arm_1512");
    let r = rows
        .iter()
        .find(|r| r["body"] == 3 && r["witness"] == "Edge(bb4[4], bb5[0])")
        .unwrap();
    assert_eq!(r["fact"]["kind"], "CallerBoundary");
    assert_eq!(r["contrast"]["other"], "bb6[0]");
    assert_eq!(r["contrast"]["use_at"], "bb6[4]");
    assert_eq!(r["explain"],"From here, the function needs r when c is false and has no direct use for it when c is true.");
    assert_eq!(
        r["brief"],
        "Direct use of r when c is false, none when c is true."
    );
}

#[test]
fn three_different_pattern_moves_feed_one_borrow_end_and_drop() {
    // three: y (_3) comes from t.1, t.2 or t.3. bb1, bb4 and bb5
    // all enter bb6. bb6[6] borrows _3 for formatting. '?3 expires
    // at the normal return of _print. bb10[5] then drops _3.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "or_pattern_join_review");
    let dot = rows
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("y@b3_p0@L3:dot"))
        .collect::<Vec<_>>();
    assert_eq!(dot.len(), 3);
    for (r, (kind, at)) in dot.iter().zip([
        ("Borrow", "Point(At(bb6[6]))"),
        ("End", "Edge(bb9[4], bb10[0])"),
        ("Drop", "Point(At(bb10[5]))"),
    ]) {
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["witness"], at);
        assert!(r["arm"].is_null());
    }
    assert_eq!(dot[0]["fact"]["loan"], dot[1]["fact"]["loan"]);
    assert_eq!(dot[0]["fact"]["loan"]["source"]["name"], "y");
}

#[test]
fn assertions_distinguish_operands_and_the_earlier_success() {
    // c15_01, bb1 builds (_6, _8) then _10 = copy (_5.1: &i32)
    // and _13 = copy (*_10). bb1[22] compares _12 to _13. bb3
    // diverges, bb2 starts the second assertion about *_2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_01_box_deref");
    let r = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb1[8]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(
        r["route"],
        json!(["bb1[8]", "bb1[9]", "bb1[16]", "bb1[21]", "bb1[22]"])
    );
    assert_eq!(r["fact"]["usage"]["Assertion"]["operand"], 1);
    assert_eq!(
        r["brief"],
        "Borrow x for assert_eq! (shared), copy the right operand."
    );
    let next = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb2[14]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(next["label"], "After the preceding assert_eq! succeeds, ");
    assert_eq!(next["arm"], "bb1[23] -> bb2[0]");
    assert_eq!(next["cue"]["AssertSuccess"]["failure"], "bb3[18]");
    assert!(next["explain"]
        .as_str()
        .unwrap()
        .contains("borrows *y by shared reference"));
    // c13_06, _18 = copy (_12.0: &Vec<i32>), _21 = &(*_18),
    // PartialEq::eq(move _21, move _22). The failure handler's
    // extra argument in bb13 is not part of this comparison.
    let (_, side) = render_with_census(dir.path(), "c13_06_iter_map_collect", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["witness"] == "Point(At(bb7[7]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(
        r["route"],
        json!(["bb7[7]", "bb10[2]", "bb10[7]", "bb10[12]", "bb10[15]"])
    );
    assert_eq!(r["fact"]["usage"]["Assertion"]["reborrow"], true);
    assert_eq!(
        r["brief"],
        "Borrow v2 for assert_eq! (shared), reborrow for the left operand."
    );
    let covered = side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
        .collect::<Vec<_>>();
    assert_eq!(covered.len(), 1);
    assert_eq!(covered[0]["transport"]["proof"]["final_at"], "bb10[15]");
}

#[test]
fn a_synthetic_result_arrow_requires_its_exact_unnamed_destination() {
    // main, bb4[10] _9 = <Tweet as Summary>::summarize(move _10)
    // -> bb5. The temporary is dropped in bb8, following _print.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_03_trait_impl");
    let r = rows
        .iter()
        .find(|r| r["fact"]["via"]["ForFormatting"].is_object())
        .unwrap();
    assert_eq!(r["mark"], "summarize>(temporary)@L18:arrow:move");
    assert_eq!(r["witness"], "Edge(bb4[10], bb5[0])");
    assert_eq!(r["fact"]["dest"]["id"], json!({"local":9,"projection":[]}));
    assert_eq!(r["explain"],"This temporary receives the value returned by summarize for println! to borrow by shared reference.");
    assert_eq!(
        r["brief"],
        "Store summarize’s result in this temporary for println! to borrow by shared reference."
    );
    assert!(rows.iter().any(|d| d["witness"] == "Point(At(bb8[2]))"
        && d["fact"]["place"]["id"] == r["fact"]["dest"]["id"]));
}

#[test]
fn join_result_is_passed_to_unwrap_on_the_receiving_calls_icon() {
    // c13_04 main, _6 = spawn(move _7), _5 = JoinHandle::join(move _6)
    // -> bb5, then _4 = Result::unwrap(move _5). Only this last input
    // belongs on the receiving icon.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c13_04_thread_spawn_move", true);
    let icons = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["role"] == "fn")
        .collect::<Vec<_>>();
    assert_eq!(icons.len(), 1);
    let r = icons[0];
    assert_eq!(r["mark"], "unwrap>@L7:fn:call");
    assert_eq!(r["home"], "Operand(bb5[1])");
    assert_eq!(r["route"], json!(["bb4[1]", "bb5[1]"]));
    assert_eq!(r["fact"]["passed"]["local"], 5);
    assert_eq!(
        r["explain"],
        "The result of join moves to parameter 1 of unwrap."
    );
    assert_eq!(r["brief"], "Move join’s result to parameter 1 of unwrap.");
    assert!(a["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["proof"] == r["id"] && o["stmt"] == "4#Init@bb4[1]~bb5[0]/result"));
}

#[test]
fn return_arrows_distinguish_a_builder_a_component_and_an_integer_cast() {
    // _0 = must_use::<String>(move _2) at the outer format! expansion.
    // _0 = User { active: const true, username: move _3, email: move _4 }.
    // _3 = String::len(move _4) -> bb1, _0 = move _3 as i32 (IntToInt).
    for (name, home, route, e, b) in [
        (
            "c10_03_trait_impl",
            "bb4[3]",
            json!(["bb4[3]"]),
            "This function returns the String that format! builds.",
            "Return the formatted String.",
        ),
        (
            "c5_03_build_user_shorthand",
            "bb0[4]",
            json!(["bb0[4]"]),
            "A constant goes into field active of the return value.",
            "Put a constant in field active of the return value.",
        ),
        (
            "c9_08_unwrap_or_else",
            "bb1[1]",
            json!(["bb0[3]", "bb1[1]"]),
            "The return value is the result of len cast to i32.",
            "Return len’s result as i32.",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, a) = render_with_census(dir.path(), name, true);
        let r = a["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["role"] == "arrow" && r["home"] == format!("Operand({home})"))
            .unwrap();
        assert_eq!(r["route"], route);
        assert_eq!(r["explain"], e);
        assert_eq!(r["brief"], b);
        assert_eq!(r["fact"]["dest"]["id"]["local"], 0);
        assert!(a["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == home));
    }
}

#[test]
fn call_logos_follow_the_for_and_question_mark_language_items() {
    // first_word: _6 = Iterator::enumerate(move _7),
    // _5 = IntoIterator::into_iter(move _6).
    // sum: _5 = str::parse(move _6), _4 = Try::branch(move _5).
    // The Continue target of switchInt at bb2[3] makes the second
    // parse call in bb5, and only that call supplies _14 to bb8.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, call, receiver, slot, explain) in [
        (
            "c4_07_first_word_loop",
            "bb2[1]",
            "bb3[1]",
            6,
            "The result of enumerate moves to the for loop’s into_iter call.",
        ),
        (
            "x15_question_in_main_style",
            "bb0[5]",
            "bb1[1]",
            5,
            "The result of parse moves to the ? operator.",
        ),
        (
            "x15_question_in_main_style",
            "bb5[12]",
            "bb8[1]",
            14,
            "When the earlier ? succeeds, the result of parse moves to the ? operator.",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["role"] == "fn" && r["route"] == json!([call, receiver]))
            .unwrap();
        assert_eq!(r["fact"]["passed"]["local"], slot);
        assert_eq!(r["home"], format!("Operand({call})"));
        assert_eq!(r["explain"], explain);
        if slot == 14 {
            assert_eq!(r["arm"], "bb2[3] -> bb5[0]");
        }
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == receiver));
    }
}

#[test]
fn a_handoff_as_input_does_not_suppress_the_next_handoff_as_result() {
    // shoes_in_size _4 = into_iter(move _5), _3 = filter(move _4, move _6),
    // _0 = collect(move _3). Both deliveries have different normal edges.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_07_into_iter_filter");
    for (slot, callee, receiver) in [(4, "into_iter", "filter"), (3, "filter", "collect")] {
        let relays = rows
            .iter()
            .filter(|r| {
                r["fact"]["kind"] == "Relay"
                    && r["fact"]["callee"] == callee
                    && r["fact"]["receiver"] == receiver
            })
            .collect::<Vec<_>>();
        assert_eq!(relays.len(), 1);
        assert_eq!(relays[0]["fact"]["passed"]["local"], slot);
    }
    // main: _2 = box_assume_init_into_vec_unsafe(move _3),
    // _1 = RefCell::<Vec<i32>>::new(move _2).
    let (_, rows) = render(dir.path(), "c15_07_refcell_borrow_mut");
    let r = rows
        .iter()
        .find(|r| r["fact"]["via"]["WithInputs"]["producer"] == "vec!")
        .unwrap();
    assert_eq!(r["fact"]["via"]["WithInputs"]["first"]["call"], "bb2[1]");
    assert_eq!(
        r["fact"]["via"]["WithInputs"]["first"]["temporary"]["local"],
        2
    );
    assert_eq!(r["witness"], "Edge(bb3[1], bb4[0])");
}

#[test]
fn a_reborrow_names_only_the_actual_deref_target() {
    // longest(move _4, move _8) reborrows the two &str destinations
    // of <String as Deref>::deref. iter_mut takes &mut [i32].
    // <MyBox<String> as Deref>::deref gives &String, then the
    // second deref takes &_7's referent and returns &str for hello.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, call, ty, slot, receiver, kind) in [
        (
            "c10_07_longest_inner_scope",
            "bb2[8]",
            "str",
            1,
            "longest",
            "Shared",
        ),
        (
            "c10_07_longest_inner_scope",
            "bb3[8]",
            "str",
            2,
            "longest",
            "Shared",
        ),
        (
            "c13_08_iter_mut",
            "bb3[9]",
            "[i32]",
            1,
            "iter_mut",
            "Mutable",
        ),
        (
            "c15_04_mybox_deref_coercion",
            "bb2[11]",
            "String",
            1,
            "deref",
            "Shared",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Relay"
                    && r["witness"]
                        .as_str()
                        .unwrap()
                        .starts_with(&format!("Edge({call},"))
            })
            .unwrap();
        assert_eq!(r["fact"]["receiver"], receiver);
        assert_eq!(r["fact"]["argument"], slot);
        assert_eq!(r["fact"]["mode"]["Reborrow"]["kind"], kind);
        assert_eq!(r["fact"]["mode"]["Reborrow"]["target"], ty);
        assert!(r["brief"]
            .as_str()
            .unwrap()
            .contains(&format!("Reborrow {ty} through")));
        if slot == 2 {
            assert_eq!(r["explain"],"Parameter 2 of longest receives a shared reborrow of the str from deref on string2.");
        }
    }
}

#[test]
fn two_immutable_aliases_keep_their_own_reborrows_at_the_source_exit() {
    // alias_d_copy: _2 = &'?4 _1, _3 = copy _2.
    // '?5 borrows (*_2), '?8 borrows (*_3). All three regions
    // include _print at bb6[4] and exclude its continuation bb7[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "alias_d_copy");
    let at = rows
        .iter()
        .filter(|r| {
            r["mark"] == "s@L12:dot:static_reacquire" && r["fact"]["link"]["holder"].is_object()
        })
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 2);
    for (i, name, read, copies) in [
        (0, "x", "bb1[12]", json!([])),
        (1, "y", "bb2[6]", json!(["bb1[5]"])),
    ] {
        let r = at[i];
        assert_eq!(r["witness"], "Edge(bb6[4], bb7[0])");
        assert_eq!(r["fact"]["loan"]["issue"], read);
        assert_eq!(r["fact"]["link"]["input"]["issue"], "bb1[2]");
        assert_eq!(r["fact"]["link"]["holder"]["name"], name);
        assert_eq!(r["fact"]["link"]["copies"], copies);
        assert_eq!(
            r["brief"],
            format!(
                "End both shared reborrows of *{name} (s) for argument {} of two.",
                i + 1
            )
        );
    }
}

#[test]
fn a_single_call_can_carry_two_distinct_borrow_issuances() {
    // _8 = &'?5 (*_2), _7 = &'?6 (*_8), then deref(move _7).
    // These shared reborrows have no BorrowIndex in the NLL dump.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "alias_d_copy", true);
    let rec = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["usage"]["Argument"]["second"]["at"] == "bb1[13]")
        .unwrap();
    assert_eq!(rec["fact"]["loan"]["region"], 5);
    assert_eq!(rec["fact"]["usage"]["Argument"]["region"], 6);
    assert_eq!(
        rec["fact"]["usage"]["Argument"]["second"]["index"],
        Value::Null
    );
    assert_eq!(rec["route"], json!(["bb1[12]", "bb1[13]", "bb1[14]"]));
    assert_eq!(
        rec["brief"],
        "Borrow *x (shared), reborrow for parameter 1 of deref (shared)."
    );
    for (cut, member) in [("bb1[12]", 0), ("bb1[13]", 1)] {
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == rec["id"]
                && o["role"] == "Borrow"
                && o["member"] == member
                && o["stmt"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("@{cut}/loan"))));
    }
}

#[test]
fn two_reborrows_through_one_alias_end_with_distinct_argument_numbers() {
    // main: _7 = &'?5 (*_2) -> _6 -> _5 -> _4,
    // _11 = &'?8 (*_2) -> _10 -> _9 -> _8. The call to two
    // takes (move _4, move _8). Both expire on bb6[4] -> bb7.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "proof_reborrow_issues");
    for (read, slot) in [("bb1[9]", 1), ("bb2[6]", 2)] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["issue"] == read)
            .unwrap();
        assert_eq!(r["witness"], "Edge(bb6[4], bb7[0])");
        assert_eq!(r["fact"]["link"]["prepared"]["argument"], slot);
        assert_eq!(r["fact"]["link"]["prepared"]["route"][4], "bb3[2]");
        assert_eq!(
            r["brief"],
            format!("End both shared reborrows of *x (s) for argument {slot} of two.")
        );
    }
}

#[test]
fn an_exit_drop_can_also_end_the_guard_loan() {
    // loop_in_arm stores the break value (_7 = move _2), then
    // drops _9. ElaborateDrops retains drop(_9) on this arm.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_join_boundaries_1966");
    let v = rows
        .iter()
        .filter(|r| {
            r["mark"].as_str().unwrap().starts_with("_guard@b15_p3@L80")
                && r["fact"]["kind"] == "Drop"
        })
        .collect::<Vec<_>>();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0]["witness"], "Point(At(bb3[10]))");
    assert_eq!(v[0]["departure"], "bb3[9]");
    assert_eq!(v[0]["brief"], "When flag is true, drop _guard.");
    assert!(v[0]["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb3[10], bb4[0])"));
}

#[test]
fn scope_on_a_shared_terminal_keeps_the_other_columns_drop() {
    // g breaks after the comparison, drops _15, then kills _14.
    // The drop survives elaboration at bb8[3].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "collection_drop_holds_exit");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "w@L23:dot:exit_path_drop" && r["fact"]["kind"] == "Drop")
        .unwrap();
    assert_eq!(r["departure"], "bb10[1]");
    assert_eq!(r["witness"], "Point(At(bb10[3]))");
    assert_eq!(r["brief"], "When the comparison is true, drop w.");
    assert!(r["context"].as_str().unwrap().contains("At(bb15[1])"));
}

#[test]
fn several_terminal_inputs_on_one_normal_return() {
    // infor: len, cast, checked addition -> _0, then drop(_15),
    // drop(_6) and drop(_2). The drop of moved _1 is eliminated.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "breakless_loop_return_1041");
    let at = rows
        .iter()
        .filter(|r| {
            r["body"] == 9 && r["fact"]["kind"] == "Drop" && r["fact"]["exit"] == json!([11, 0])
        })
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 3);
    for (local, cut, name) in [
        (15, "bb11[4]", "u"),
        (6, "bb16[5]", "this iterator"),
        (2, "bb18[2]", "f"),
    ] {
        let r = at
            .iter()
            .find(|r| r["fact"]["place"]["id"]["local"] == local)
            .unwrap();
        assert_eq!(r["witness"], format!("Point(At({cut}))"));
        assert_eq!(r["brief"], format!("When next returns Some, drop {name}."));
        for sample in ["bb9[3]", "bb10[4]", "bb11[0]"] {
            assert!(r["context"]
                .as_str()
                .unwrap()
                .contains(&format!("Before({sample})")));
        }
    }
}

#[test]
fn replacement_at_the_common_merge_follows_both_arms() {
    // bb16[9] selects bb17 or bb21. Both runs end in goto bb25.
    // Elaboration retains drop(_37) and then _37 = move _50.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "assign_branch_holder_1455");
    let pair = rows
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("v@L29:dot:"))
        .collect::<Vec<_>>();
    assert_eq!(pair.len(), 2);
    for (r, kind, cut) in [(pair[0], "Drop", "bb25[1]"), (pair[1], "Store", "bb26[0]")] {
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["witness"], format!("Point(At({cut}))"));
        assert_eq!(r["arm"], Value::Null);
        assert!(r["context"].as_str().unwrap().contains("Before(bb25[0])"));
        assert!(r["evidence"]
            .as_str()
            .unwrap()
            .contains("all legs of bb16[9] rejoin at bb25[0]"));
    }
    assert_eq!(
        pair[0]["explain"],
        "Rust drops the old value in v before replacing it."
    );
}

#[test]
fn call_marker_carries_input_before_the_transfer_to_into_iter() {
    // Each method returns an iterator. The IntoIterator lang item
    // consumes that very local on its sole normal return edge.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, method, input, call, into, tmp) in [
        (
            "c13_08_iter_mut",
            "iter_mut",
            "bb3[9]",
            "bb4[2]",
            "bb5[1]",
            6,
        ),
        (
            "c8_11_string_chars",
            "chars",
            "bb1[7]",
            "bb2[2]",
            "bb3[1]",
            3,
        ),
        (
            "c8_14_hashmap_entry",
            "split_whitespace",
            "bb1[5]",
            "bb1[6]",
            "bb2[1]",
            5,
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let r = rows
            .iter()
            .find(|r| r["fact"]["mode"]["ForLoop"] == "Move" && r["route"] == json!([call, into]))
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["fact"]["passed"]["local"], tmp);
        assert_eq!(
            r["explain"],
            format!("The result of {method} moves to the for loop’s into_iter call.")
        );
        let prior = rows
            .iter()
            .find(|p| p["node"] == r["node"] && p["delivery"] == call)
            .unwrap();
        assert!(prior["range"][1].as_u64().unwrap() < r["range"][0].as_u64().unwrap());
        assert_eq!(prior["node"], r["node"]);
        assert!(prior["witness"].as_str().unwrap().contains(input));
        assert_eq!(prior["delivery"], call);
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == into));
    }
}

#[test]
fn a_static_read_has_an_address_and_a_named_const_does_not() {
    let dir = tempfile::tempdir().unwrap();
    // In main rustc uses _1 = const MAX_POINTS directly.
    let (_, rows) = render(dir.path(), "m_18_const");
    let c = rows
        .iter()
        .find(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "MAX_POINTS")
        .unwrap();
    assert_eq!(c["route"], json!(["bb0[1]"]));
    assert_eq!(
        c["explain"],
        "x now holds the copyable value of the constant MAX_POINTS."
    );
    // _2 = const {alloc2: &&str}, _1 = copy (*_2).
    // The dump identifies alloc2 as static GREETING.
    let (_, side) = render_with_census(dir.path(), "x09_static_item", true);
    let g = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["origin"]["StaticRead"]["item"] == "GREETING")
        .unwrap();
    assert_eq!(g["route"], json!(["bb0[2]", "bb0[3]"]));
    assert_eq!(
        g["explain"],
        "g now holds a copy of the shared reference in the static GREETING."
    );
    assert_eq!(
        side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["proof"] == g["id"] && row["role"] == "Transport")
            .count(),
        1
    );
    // EMPTY has type Vec<i32>. It is not a primitive Copy constant.
    let (_, rows) = render(dir.path(), "const_static_read");
    assert!(!rows
        .iter()
        .any(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "EMPTY"));
    assert_eq!(
        rows.iter()
            .filter(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "LIMIT")
            .count(),
        2
    );
}

#[test]
fn generic_fn_traits_take_the_actual_receiver_and_argument_tuple() {
    // Fn::call on &_1, FnMut::call_mut on &mut _1, and
    // FnOnce::call_once on a move of _1. All pass _3 as a tuple.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, kind, text) in [
        (
            "c13_05_closure_to_fn",
            "Fn",
            "The Fn call takes a shared reference to f.",
        ),
        (
            "bkfix3_review",
            "FnMut",
            "The FnMut call takes a mutable reference to f.",
        ),
        (
            "closure_arg_move_captures",
            "FnOnce",
            "f moves to the FnOnce call.",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["to"]["Invocation"]["kind"] == kind && r["witness"] == "Point(At(bb0[1]))"
            })
            .unwrap();
        assert_eq!(r["explain"], text);
        assert_eq!(r["delivery"], "bb0[4]");
        assert!(rows.iter().any(|p| p["body"] == r["body"]
            && p["witness"] == "Edge(bb0[4], bb1[0])"
            && p["explain"] == "The call to f supplies this function’s return value."));
    }
}

#[test]
fn boxed_trait_object_receiver_is_not_a_concrete_closure() {
    // plain: _7 = &_2, _8 = (1,), _6 = <Box<dyn Fn> as Fn>::call(move _7, move _8).
    check(
        "boxed_closure_borrow_1104",
        &[
            (
                "k@L46:call:",
                "The Fn call takes a shared reference to k.",
                "Borrow k for the Fn call (shared).",
            ),
            ("k>a@L46:arrow:", "a receives the value returned by k.", "k"),
        ],
        &["the closure in k."],
    );
}

#[test]
fn each_argument_has_its_own_pair_of_region_exits() {
    // In main _17 = &'?7 (*_2), _16 = &'?8 (*_17).
    // The second operand uses _21 = &'?10 (*_2), _20 = &'?11 (*_21).
    // All four regions include bb14[4] but exclude bb15[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "alias_d_repeat", true);
    for (argument, a, b, region) in [(1, "bb8[5]", "bb8[6]", 8), (2, "bb10[6]", "bb10[7]", 11)] {
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["secondary"]["site"]["at"] == b)
            .unwrap();
        assert_eq!(r["fact"]["loan"]["issue"], a);
        assert_eq!(r["witness"], "Edge(bb14[4], bb15[0])");
        assert_eq!(r["fact"]["secondary"]["region"], region);
        assert_eq!(r["brief"],format!("When next returns Some, end shared borrow of *x and its reborrow for argument {argument} of two."));
        let mut slots = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["proof"] == r["id"] && o["role"] == "BorrowEnd")
            .map(|o| o["member"].as_u64().unwrap())
            .collect::<Vec<_>>();
        slots.sort_unstable();
        assert_eq!(slots, [0, 1]);
    }
}

#[test]
fn an_unnamed_argument_still_needs_the_exact_formatting_field_and_shared_borrow() {
    // _9 = summarize(...), _8 = &'?7 _9, _7 = (move _8,),
    // _13 = &'?8 (*(_7.0: &String)), new_display(move _13).
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c10_03_trait_impl", true);
    let obligation = a["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["stmt"] == "10#transport:4")
        .unwrap();
    let r = &a["records"][obligation["proof"].as_u64().unwrap() as usize];
    let via = &r["fact"]["via"]["ForFormatting"];
    assert_eq!(via["loan"]["region"], 7);
    assert_eq!(via["loan"]["source"], r["fact"]["dest"]);
    assert_eq!(via["formatting"]["field"], 0);
    assert_eq!(via["formatting"]["passed"]["local"], 13);
    assert_eq!(
        r["route"],
        json!(["bb4[10]", "bb5[1]", "bb5[2]", "bb5[8]", "bb5[9]"])
    );
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("println! to borrow by shared reference"));
}

#[test]
fn shared_exit_keeps_the_original_format_operand_distinct() {
    // stored: _14 borrows _4 for push. _20 independently borrows
    // _4 for _18.1, then _26 borrows *_18.1 for new_display.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_operand_loans_1657");
    let e: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb9[4], bb10[0])" && r["fact"]["loan"]["source"]["name"] == "c"
        })
        .collect();
    assert_eq!(e.len(), 2);
    let a = e
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb4[2]")
        .unwrap();
    let b = e
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb5[10]")
        .unwrap();
    assert_eq!(a["node"], b["node"]);
    assert!(a["fact"]["operand"].is_null());
    let f = &b["fact"]["operand"]["Formatting"];
    assert_eq!(f["field"], 1);
    assert_eq!(f["builder"], "bb6[4]");
    assert_eq!(
        b["brief"],
        "End shared borrow of c for formatting on return in println!."
    );
    assert_ne!(a["explain"], b["explain"]);
}

#[test]
fn possible_end_names_only_its_own_original_holder() {
    // if_let_ref_default: _2 (d2) = &'?4 _1 and _5 = &'?5 _1.
    // The loans enter bb5 on different predecessors.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_binding_value_1327");
    let ends: Vec<_> = rows
        .iter()
        .filter(|r| r["mark"] == "s2@L18:dot:static_reacquire")
        .collect();
    assert_eq!(ends.len(), 2);
    for (region, present, text) in [
        (
            4,
            "bb4[4]",
            "End possible shared borrow of s2 created for d2.",
        ),
        (5, "bb3[4]", "End possible shared borrow of s2."),
    ] {
        let r = ends
            .iter()
            .find(|r| r["fact"]["loan"]["region"] == region)
            .unwrap();
        assert_eq!(r["fact"]["possible"]["present"], present);
        assert_eq!(r["brief"], text);
    }
}

#[test]
fn immediate_receiver_between_shared_uses_has_its_own_exit() {
    // _11 = &'?11 mut _2. push(move _11, const '1') -> bb5.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "repoint_occurrences");
    let r = rows
        .iter()
        .find(|r| {
            r["witness"] == "Edge(bb4[5], bb5[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["issue"] == "bb4[4]"
        })
        .unwrap();
    assert_eq!(r["fact"]["operand"]["Parameter"], 1);
    assert_eq!(
        r["explain"],
        "The mutable borrow of s for parameter 1 ends when push returns."
    );
}

#[test]
fn nested_pair_of_reborrow_arguments_identifies_both_endings() {
    // _105 and _107 borrow _1. Reborrows _104 and _106 enter
    // longest in order. Both original regions end as take_gen returns.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/rv3_1969_00016");
    let pair: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb50[2], bb51[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["source"]["name"] == "s"
        })
        .collect();
    assert_eq!(pair.len(), 2);
    for (i, issue, via) in [(1, "bb49[11]", "bb49[12]"), (2, "bb49[15]", "bb49[16]")] {
        let r = pair
            .iter()
            .find(|r| r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(
            r["fact"]["operand"]["Reborrow"]["route"],
            json!([issue, via, "bb49[17]"])
        );
        assert_eq!(r["explain"],format!("The shared borrow of s used for parameter {i} of longest ends when take_gen returns."));
        assert!(r["brief"]
            .as_str()
            .unwrap()
            .contains(&format!("parameter {i} of longest")));
    }
}
