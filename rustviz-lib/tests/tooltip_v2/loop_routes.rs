//! Paths to the break can be unreadable even if every path
//! starting another iteration leaves the place initialized.
use super::*;

fn check(fixture: &str, name: &str, rows: &str, moved: bool, sides: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    let (explain, brief) = if moved {
        (format!("After the loop, {name} may have been moved out on an earlier path, so you can’t read it here."),
         format!("After the loop, {name} may have moved. No read here."))
    } else {
        (format!("After the loop, {name} may have no value here. You can’t read it until it has a value."),
         format!("After the loop, {name} may have no value. No read here."))
    };
    for segment in ["", "#2", "#3"] {
        let id = format!("{name}@L{rows}:branch_line:full_privilege_uninit{segment}");
        let r = records.iter().find(|r| r["mark"] == id).unwrap();
        assert!(
            r["cue"]["LoopExit"]["operation"].is_string(),
            "{id} {:?}",
            r["cue"]
        );
        assert!(r["witness"].as_str().unwrap().starts_with("DrawnSpan"));
        assert!(r["evidence"].as_str().unwrap().contains("explicit break"));
        assert_eq!(
            r["fact"]["access"],
            if moved {
                json!({"Moved":{"possible":true}})
            } else {
                json!("Unavailable")
            }
        );
        for tag in ["", "/line"] {
            if !sides && !tag.is_empty() {
                continue;
            }
            let key = format!("{id}{tag}");
            let n = doc
                .descendants()
                .find(|n| n.attribute("data-rv-id") == Some(key.as_str()))
                .unwrap();
            assert_eq!(n.attribute("data-rv-state"), Some("full_privilege_uninit"));
            assert_eq!(n.attribute("data-rv-rule"), Some("loop_exit"));
            assert_eq!(n.attribute(replay::TEXT), Some(explain.as_str()), "{key}");
            assert_eq!(n.attribute(replay::BRIEF), Some(brief.as_str()), "{key}");
        }
    }
}

#[test]
fn break_before_first_assignment_does_not_follow_the_back_edge() {
    // &s gives E0381 at the break and after it, and succeeds on the latch.
    check("deferred_init_loop_break", "s", "13-17", false, false);
}
#[test]
fn a_copy_field_is_unreadable_after_the_owner_moved() {
    // drop(p) precedes the loop. Reading p.n here gives E0382.
    check("loop_given_round_1001", "p.n", "113-117", true, false);
}
#[test]
fn tail_break_of_one_match_arm_reaches_the_shared_join() {
    // &u is E0382 both at the break and between the closing braces.
    check("loop_maybe_init_in_arm_1495", "u", "34-36", true, true);
}

#[test]
fn a_continue_before_the_gap_does_not_repeat_from_the_gap() {
    let audit = attachment_example("loop_witness");
    let rows = audit["records"].as_array().unwrap();
    for tag in ["", "/side1", "/side2"] {
        let id = format!("s@L7-11:branch_line:full_privilege{tag}");
        let r = rows.iter().find(|r| r["mark"] == id).unwrap();
        assert_eq!(r["explain"], "s owns its String.");
        assert_eq!(r["brief"], "s owns its String.");
    }
}

#[test]
fn ordinary_repetition_keeps_its_permission() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "if_exit_borrow_end");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "t@L34-36:line:full_privilege")
        .unwrap();
    assert_eq!(
        r["explain"],
        "Every path that repeats the loop leaves t initialized for the next iteration."
    );
    assert_eq!(
        r["brief"],
        "t is initialized going into the next iteration."
    );
    assert!(r["fact"]["access"]["LoopBack"]["head"].is_number());
}

/// L48–51 skips the diverging block. After the use on L52 the loan
/// ends but the slot is still initialized up to its scope exit on L53.
#[test]
fn successful_let_else_resumes_before_the_loop_closes() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), "let_else_borrow_ends_in_else_1573");
    let doc = Document::parse(&svg).unwrap();
    for (rows, state, rule) in [
        ("48-51", "full_privilege_gray", "inactive_arm"),
        ("52-53", "full_privilege", "observed"),
    ] {
        let base = format!("t@L{rows}:branch_line:{state}");
        for tag in [
            "", "/side1", "/side2", "#2", "#2/side1", "#2/side2", "/bevel1", "/bevel2",
        ] {
            let key = format!("{base}{tag}");
            let n = doc
                .descendants()
                .find(|n| n.attribute("data-rv-id") == Some(key.as_str()))
                .unwrap_or_else(|| panic!("missing {key}"));
            assert_eq!(n.attribute("data-rv-rule"), Some(rule));
            let (explain, brief) = if rule == "inactive_arm" {
                (
                    "This path skips the else branch.",
                    "This path skips the else branch.",
                )
            } else if tag.starts_with("/bevel") {
                (
                    "This line tracks t in the successful match.",
                    "This line tracks t in the successful match.",
                )
            } else {
                if matches!(tag, "" | "#2") {
                    let r = records.iter().find(|r| r["mark"] == key).unwrap();
                    assert_eq!(r["fact"]["access"], "ReferenceSlot");
                    assert_eq!(r["fact"]["place"]["ty"], "MutRef");
                    assert!(r["witness"].as_str().unwrap().starts_with("Span {"));
                    assert_eq!(r["fact"]["span"]["samples"], 5);
                }
                (
                    "t holds a mutable reference here.",
                    "t holds a mutable reference.",
                )
            };
            assert_eq!(n.attribute(replay::TEXT), Some(explain), "{key}");
            assert_eq!(n.attribute(replay::BRIEF), Some(brief), "{key}");
        }
    }
}

fn heads(fixture: &str, starts: &[(&str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    for &(id, prefix) in starts {
        let n = review_paths::at(&doc, id);
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = n.attribute(attr).unwrap();
            assert!(words.starts_with(prefix), "{fixture} {id} {words}");
            if !prefix.starts_with("On each") {
                assert!(!words.contains("each pass"), "{words}");
            }
        }
        if prefix == "After the loop, " {
            assert!(records.iter().any(|r| r["mark"] == id
                && r["evidence"]
                    .as_str()
                    .unwrap()
                    .contains("all normal loop exits reach this point")));
        }
    }
}

#[test]
fn a_return_value_after_the_loop_moves_once() {
    heads(
        "p4_loop_continuation",
        &[
            ("value@b10_p1>caller@L53:arrow:move", "After the loop, "),
            ("value@b10_p1@L53:dot:move", "After the loop, "),
            ("done@L54:dot:owner_go_out_of_scope", "After the loop, "),
            ("once@L72:dot:acquire", "When ready() is true, "),
            ("once>caller@L75:arrow:move", "After the loop, "),
        ],
    );
}

#[test]
fn formatting_on_the_common_continuation_is_after_the_loop() {
    heads(
        "if_exit_borrow_end",
        &[
            ("t@L37:call:pass_by_static_reference", "After the loop, "),
            ("t@L37:dot:static_lend+static_reacquire", "After the loop, "),
            ("n@L38:dot:owner_go_out_of_scope", "After the loop, "),
        ],
    );
}

#[test]
fn the_other_branch_can_still_repeat() {
    heads(
        "loop_value_returned_1171",
        &[
            (
                "line>caller@L13:arrow:move",
                "When line.is_empty() is false, ",
            ),
            (
                "line@L15:dot:owner_go_out_of_scope",
                "On each pass where line.is_empty() is true, ",
            ),
        ],
    );
}

#[test]
fn a_for_loop_always_returning_its_first_item() {
    heads(
        "breakless_loop_return_1041",
        &[
            ("s@L20:dot:acquire", "If the loop gets an item, "),
            (
                "s>v@b4_p0@L21:arrow:static_die",
                "If the loop gets an item, ",
            ),
            (
                "s@L21:call:pass_by_static_reference",
                "If the loop gets an item, ",
            ),
        ],
    );
}

#[test]
fn the_iterator_destructor_runs_on_its_own_exit() {
    heads(
        "exit_maybe_moved_1194",
        &[("(temporary)@b9_p0@L71:dot:exit_path_drop", "When x &gt; 1, ")],
    );
}
