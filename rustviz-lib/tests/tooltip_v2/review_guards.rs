//! Guard use precedes commitment to the binding. All cases use MIR
//! on the pinned nightly. Edits are in review98-source.tar.gz.
use super::{
    replay,
    review_paths::{at, inspect},
};

fn moved(name: &str, src: &str, owner: &str, view: usize, commit: usize, events: &str) {
    // &a (or &r) still works in the guard. It fails with E0382 in the
    // arm. For a failed guard, the original value can be consumed.
    inspect(name, src, |doc| {
        let split = at(doc, &format!("{owner}@L{view}:dot:branch"));
        let live = at(doc, &format!("{owner}@L{view}:dot:static_lend"));
        let decision = at(doc, &format!("{owner}@L{commit}:dot:{events}"));
        for key in [replay::TEXT, replay::BRIEF] {
            let pending = split.attribute(key).unwrap_or_default();
            assert!(
                !pending.contains("moved") && !pending.contains("move from"),
                "{pending}"
            );
            let loan = live.attribute(key).unwrap();
            assert!(loan.contains("guard") && loan.contains(owner), "{loan}");
            let words = decision.attribute(key).unwrap();
            let (release, denial) = words.split_once("moved to x").expect(words);
            assert!(
                release.starts_with("If the guard succeeds, ") && release.contains("ends"),
                "{words}"
            );
            assert!(
                denial.contains("can’t use") || denial.contains("Unusable"),
                "{words}"
            );
        }
    });
}

#[test]
fn string_stays_put_during_a_short_circuit_guard() {
    moved("guardbare", GUARDBARE, "a", 3, 6, "static_reacquire+move");
}
#[test]
fn unique_reference_moves_on_the_success_edge() {
    moved(
        "freezeref",
        FREEZEREF,
        "r",
        4,
        7,
        "static_reacquire+move+hold_end",
    );
}

fn exit(name: &str, src: &str, decision: usize, join: usize, tail: usize) {
    // In the arm one can use x, but dropping it and using it again
    // fails E0382. At the tail x is out of scope (E0425). The while
    // example can still read the whole t there.
    inspect(name, src, |doc| {
        let before = at(doc, &format!("x@L{decision}:dot:exit_path_drop"));
        // At the loop tail x no longer exists, even as a bare receipt.
        let late = format!("x@L{tail}:dot:");
        assert!(!doc.descendants().any(|n| n
            .attribute("data-rv-id")
            .is_some_and(|id| id.starts_with(&late))));
        let subject = at(doc, &format!("t@L{decision}:dot:exit_path_scope_end"));
        // The arms meet on the last row of the match. In guardloop that
        // is above the tail, the last row of the loop's body.
        let parent = if join == tail {
            at(
                doc,
                &format!("t@L{tail}:dot:static_reacquire+move+branch_join+owner_go_out_of_scope"),
            )
        } else {
            at(doc, &format!("t@L{join}:dot:branch_join"));
            at(
                doc,
                &format!("t@L{tail}:dot:static_reacquire+move+owner_go_out_of_scope"),
            )
        };
        for key in [replay::TEXT, replay::BRIEF] {
            let text = before.attribute(key).unwrap();
            let (receipt, drop) = text.split_once("moved from the String in t").expect(text);
            assert!(
                receipt.starts_with("If the guard succeeds, x ") && drop.contains("dropped"),
                "{text}"
            );
            let partial = subject.attribute(key).unwrap();
            assert!(
                partial.contains("If the guard succeeds")
                    && partial.contains("ends")
                    && partial.contains("use t as a whole"),
                "{partial}"
            );
            assert!(!doc
                .descendants()
                .any(|n| n.attribute("data-rv-var") == Some("x")
                    && n.attribute("data-rv-line").and_then(|s| s.parse().ok()) == Some(tail)
                    && n.attribute(key)
                        .is_some_and(|s| s.contains("moved from the String in t"))));
            assert!(!parent
                .attribute(key)
                .unwrap_or("")
                .contains("use t as a whole"));
        }
    });
}
#[test]
fn guard_moves_and_drops_before_the_while_exit() {
    exit("guardloop", GUARDLOOP, 7, 9, 10);
}
#[test]
fn earlier_continue_and_return_leave_distinct_for_exits() {
    exit("guardjump", GUARDJUMP, 9, 13, 13);
}

#[test]
fn bare_break_refers_back_to_the_assignment() {
    // _7 first supplies _16 and then s on L8. At L9 s can be read,
    // while either a read or a move of x fails with E0382.
    inspect("choose", CHOOSE, |doc| {
        let mut earlier = doc.descendants().filter(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with("x@L8:dot:consumed"))
        });
        let before = earlier.next().expect("x before break");
        assert!(earlier.next().is_none());
        let exit = at(doc, "x@L9:dot:exit_path_move+exit_path_scope_end");
        for key in [replay::TEXT, replay::BRIEF] {
            let earlier = before.attribute(key).unwrap();
            assert!(
                earlier.contains(if key == replay::TEXT {
                    "value moved from x for s."
                } else {
                    "value moved from x supplies s."
                }),
                "{earlier}"
            );
            let words = exit.attribute(key).unwrap();
            assert!(
                words.contains("x already moved to s on L8")
                    && words.contains("scope")
                    && !words.contains("move from x"),
                "{words}"
            );
        }
    });
}

fn guard_link(name: &str, src: &str, binding: &str, decision: usize, loan: bool) {
    inspect(name, src, |doc| {
        let end = at(doc, &format!("t@L{decision}:dot:exit_path_scope_end"));
        let receipt = at(doc, &format!("{binding}@L{decision}:dot:exit_path_drop"));
        let number = |n: roxmltree::Node<'_, '_>, key: &str| {
            n.attribute(key).unwrap().parse::<f64>().unwrap()
        };
        let x = number(end, "cx");
        let y = number(end, "cy");
        if loan {
            // The guard holds a shared loan up to this exact exit.
            // Neither side of the last interval is a fresh pointer.
            let last = at(
                doc,
                &format!(
                    "t@L{}-{}:branch_line:partial_privilege/side1",
                    decision - 2,
                    decision - 1
                ),
            );
            let right = at(
                doc,
                &format!(
                    "t@L{}-{}:branch_line:partial_privilege/side2",
                    decision - 2,
                    decision - 1
                ),
            );
            let (a, b) = (number(last, "x2"), number(right, "x2"));
            let from = number(last, "y2");
            assert!(from < y && a < x && x < b);
            assert_eq!(number(right, "y2"), from);
            let d = format!("M {a} {from} V {y} M {b} {from} V {y}");
            let links: Vec<_> = doc
                .descendants()
                .filter(|n| {
                    n.has_tag_name("path")
                        && n.attribute("d") == Some(d.as_str())
                        && n.attribute("class") == Some("hollow")
                        && n.attribute("data-hash") == end.attribute("data-hash")
                })
                .collect();
            let [joint] = links.as_slice() else {
                panic!("the two guard rails must meet the release")
            };
            assert!(joint
                .attribute("style")
                .unwrap()
                .contains("pointer-events: none"));
            for k in ["data-rv-id", "data-rv-mark", replay::TEXT, replay::BRIEF] {
                assert!(joint.attribute(k).is_none());
            }
            return;
        }
        // The same transfer ends at the only binding dot, with the
        // same drop and the original store attached to it.
        let item = receipt
            .descendants()
            .find(|n| n.has_tag_name("circle"))
            .unwrap();
        let dx = number(item, "cx");
        assert_eq!(number(item, "cy"), y);
        let arrow = at(doc, &format!("t>{binding}@L{decision}:arrow:move"));
        let points = |tag: &str| {
            arrow
                .descendants()
                .find(|n| n.has_tag_name(tag))
                .unwrap()
                .attribute("points")
                .unwrap()
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(|v| v.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        };
        let [a, y1, c, y2] = points("polyline")[..] else {
            panic!("expected a horizontal transfer")
        };
        let [u, lo, tip, y3, v, hi] = points("polygon")[..] else {
            panic!("expected a triangular head")
        };
        assert_eq!([y1, y2, y3], [y; 3]);
        assert!(
            x < a
                && a - x < 6.
                && a < c
                && c == u
                && c == v
                && c < tip
                && tip < dx
                && dx - tip < 6.
        );
        assert!(lo < y && y < hi);
        let effects = receipt.attribute("data-rv-effect").unwrap();
        assert!(effects
            .split_whitespace()
            .any(|s| Some(s) == arrow.attribute("data-rv-effect")));
        assert_eq!(effects.matches("Init@").count(), 1);
        assert_eq!(effects.matches("Drop@").count(), 1);
        assert_eq!(
            receipt
                .attribute("data-rv-mark")
                .unwrap()
                .split_whitespace()
                .count(),
            2
        );
        assert_eq!(
            doc.descendants()
                .filter(|n| n.attribute("data-rv-var") == Some(binding)
                    && n.attribute("data-rv-kind") == Some("dot"))
                .count(),
            1
        );
    });
}
#[test]
fn while_transfer_reaches_its_drop() {
    guard_link("while_transfer", GUARDLOOP, "x", 7, false);
}
#[test]
fn for_transfer_reaches_its_drop() {
    guard_link("for_transfer", GUARDJUMP, "x", 9, false);
}
#[test]
fn guard_loan_runs_to_the_while_break() {
    guard_link("while_loan", GUARDLOOP, "x", 7, true);
}
#[test]
fn guard_loan_runs_to_the_labeled_break() {
    let src = GUARDJUMP.replace("=> break,", "=> break 'outer,");
    guard_link("labeled_loan", &src, "x", 9, true);
}
#[test]
fn a_renamed_binding_keeps_the_stored_value() {
    let src = GUARDLOOP
        .replace("Some(x)", "Some(inner)")
        .replace("x.", "inner.");
    guard_link("renamed_receipt", &src, "inner", 7, false);
}

const GUARDBARE: &str = r#"pub fn f(mut a: String, b: bool) {
    match a {
        mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => drop(a),
    }
}
"#;

const FREEZEREF: &str = r#"pub fn f(mut s: String, b: bool) {
    let r = &mut s;
    match r {
        x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#;

const GUARDLOOP: &str = r#"pub fn f(mut v: Vec<Option<String>>) {
    while let Some(t) = v.pop() {
        match t {
            Some(x) if {
                if x.is_empty() { continue; }
                x.len() == 1
            } => break,
            _ => (),
        }
    }
}
"#;

const GUARDJUMP: &str = r#"pub fn f(v: Vec<Option<String>>, mut a: String) -> String {
    'outer: for t in v {
        match t {
            Some(x) if {
                if x.is_empty() {
                    continue 'outer;
                }
                x == a
            } => break,
            Some(y) => a = y,
            None => return a,
        }
    }
    a
}
"#;

const CHOOSE: &str = r#"pub fn f(mut v: Vec<String>, mut s: String) -> String {
    loop {
        let old = s;
        let Some(x) = v.pop() else {
            return old;
        };
        if x == old {
            s = x;
            break;
        }
        s = old;
    }
    s
}
"#;

// The body first borrows _7 in bb10[4], ends loan 3 on return from
// bb10[5], then moves _7 into _18 at bb11[3] and _18 to _2 in bb12[0].
// At bb14[1] reading x is E0382. Reading s succeeds. bb21[0] ends x.
// The opposite edge goes to bb15[0] and still permits reading x.
fn recheck_assignment() -> String {
    CHOOSE.replace("s = x;", "let _n = x.len(); s = x;")
}
fn recheck_dot<'a, 'b>(doc: &'a roxmltree::Document<'b>, line: &str) -> roxmltree::Node<'a, 'b> {
    let mut dots = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-var") == Some("x")
            && n.attribute("data-rv-line") == Some(line)
    });
    let dot = dots.next().expect("missing x dot");
    assert!(dots.next().is_none(), "more than one x dot on L{line}");
    dot
}

#[test]
fn recheck_call_release_precedes_the_qualified_move() {
    inspect("before_break", &recheck_assignment(), |doc| {
        let moved = recheck_dot(doc, "8");
        for key in [replay::TEXT, replay::BRIEF] {
            let words = moved.attribute(key).unwrap();
            let head = "When matching Some and x == old, ";
            let clauses = words
                .strip_prefix(head)
                .unwrap()
                .split(head)
                .collect::<Vec<_>>();
            assert_eq!(clauses.len(), 4, "{words}");
            assert!(clauses[0].contains("len") && clauses[0].contains("borrow"));
            assert!(clauses[1].contains("borrow of x ends") && clauses[1].contains("len"));
            assert_eq!(
                clauses[2].trim(),
                if key == replay::TEXT {
                    "x’s resource has moved. You can’t use x."
                } else {
                    "x moved. Unusable."
                }
            );
            assert!(clauses[3].contains("value moved from x") && clauses[3].ends_with(" s."));
        }
    });
}
#[test]
fn recheck_break_remembers_the_assignment() {
    inspect("at_break", &recheck_assignment(), |doc| {
        let end = recheck_dot(doc, "9");
        for key in [replay::TEXT, replay::BRIEF] {
            let head = "When matching Some and x == old, ";
            let scope = if key == replay::TEXT {
                "x goes out of scope."
            } else {
                "x leaves scope."
            };
            assert_eq!(
                end.attribute(key).unwrap(),
                format!("{head}x already moved to s on L8. {head}{scope}")
            );
        }
    });
}
#[test]
fn recheck_join_keeps_only_the_bypass_anchor() {
    inspect("past_break", &recheck_assignment(), |doc| {
        let join = recheck_dot(doc, "10");
        for key in [
            replay::TEXT,
            replay::BRIEF,
            "data-rv-effect",
            "data-rv-loan",
        ] {
            assert!(
                join.attribute(key).unwrap_or("").is_empty(),
                "unexpected {key} on the surviving leg"
            );
        }
        assert_eq!(join.attribute("data-rv-event"), Some("branch_join"));
        let early = recheck_dot(doc, "8");
        let effects = early.attribute("data-rv-effect").unwrap();
        assert!(
            effects.contains("BorrowEnd@bb10[5]~bb11[0]/loan3")
                && effects.contains("Move@bb11[3]/_7"),
            "{effects}"
        );
    });
}
#[test]
fn recheck_owner_reaches_the_move_on_the_exit_arm() {
    inspect("exit_leg", &recheck_assignment(), |doc| {
        let earlier = recheck_dot(doc, "8");
        let end = recheck_dot(doc, "9");
        assert_eq!(earlier.attribute("cx"), end.attribute("cx"));
        assert_ne!(
            earlier.attribute("cx"),
            recheck_dot(doc, "7").attribute("cx")
        );
        let leg = earlier.attribute("data-rv-leg").unwrap();
        assert!(
            !leg.is_empty()
                && end
                    .attribute("data-rv-mark")
                    .unwrap()
                    .contains(&format!(";g={leg};"))
        );
        let paint = doc
            .descendants()
            .find(|n| {
                n.has_tag_name("path")
                    && n.attribute("data-hash") == earlier.attribute("data-hash")
                    && n.attribute("class") == Some("hollow")
                    && n.attribute("style")
                        .is_some_and(|s| s.contains("pointer-events: none"))
            })
            .expect("arm continues to move");
        assert!(paint.attribute("data-rv-id").is_none());
        let bounds = paint
            .attribute("d")
            .unwrap()
            .split_whitespace()
            .filter_map(|p| p.parse::<f64>().ok())
            .collect::<Vec<_>>();
        assert_eq!(bounds.len(), 10);
        let x = earlier.attribute("cx").unwrap().parse::<f64>().unwrap();
        let y = earlier.attribute("cy").unwrap().parse::<f64>().unwrap();
        assert_eq!((bounds[2] + bounds[7]) / 2., x);
        assert!(
            bounds[2] < x
                && bounds[7] > x
                && (1.0..=5.0).contains(&(y - bounds[4]))
                && bounds[4] == bounds[9]
        );
    });
}
#[test]
fn recheck_vec_receipt_states_its_path() {
    // The Vec moves in the same direction. As with String the write
    // initializes an empty slot, so the old binding has no destructor.
    let source = recheck_assignment().replace("String", "Vec<u8>");
    inspect("owned_buffer", &source, |doc| {
        let receipt = at(doc, "s@L8:dot:acquire");
        for key in [replay::TEXT, replay::BRIEF] {
            let words = receipt.attribute(key).unwrap();
            let topic = if key == replay::TEXT {
                "s receives the value moved from x."
            } else {
                "store the value moved from x in s."
            };
            assert!(
                words.starts_with(&format!("When matching Some and x == old, {topic}")),
                "{words}"
            );
            assert!(words.contains("destructor"), "{words}");
        }
    });
}
fn alternative(src: &str, line: usize) {
    // Each success block first releases the view then assigns _6.
    // The other edge goes to the wildcard without such a copy.
    inspect("guarded", src, |doc| {
        let passed = at(doc, &format!("n@L{line}:dot:static_reacquire+duplicate"));
        let failed = at(doc, &format!("n@L{line}:dot:conditional_release"));
        let receive = at(
            doc,
            &format!(
                "k@L{line}:dot:acquire+copy+static_lend+static_reacquire+owner_go_out_of_scope"
            ),
        );
        for style in [replay::TEXT, replay::BRIEF] {
            for (which, case) in [("first", "Ok"), ("second", "Err")] {
                let yes = format!("If the guard passes for the {which} pattern, ");
                let no = format!("If the guard fails for the {which} pattern, ");
                let place = format!("the {case} part of n");
                let clear = format!("the immutable borrow of {place} ends");
                let start = passed.attribute(style).unwrap();
                let release = start.find(&format!("{yes}{clear}")).expect(start);
                let transfer = if style == replay::TEXT {
                    format!("this copies {place}.")
                } else {
                    format!("copy from {place}.")
                };
                let give = if style == replay::TEXT {
                    format!("this provides a copy of {place} for k.")
                } else {
                    format!("a copy of {place} supplies k.")
                };
                let receipt = if style == replay::TEXT {
                    format!("k receives a copy of {place}.")
                } else {
                    format!("store a copy of {place} in k.")
                };
                assert!(start.find(&format!("{yes}{transfer}")).expect(start) > release);
                assert!(start.find(&format!("{yes}{give}")).expect(start) > release);
                let absent = failed.attribute(style).unwrap();
                assert!(
                    absent.contains(&format!("{no}{clear}")) && !absent.contains("cop"),
                    "{absent}"
                );
                let words = receive.attribute(style).unwrap();
                assert!(words.contains(&format!("{yes}{receipt}")), "{words}");
            }
        }
    });
}

#[test]
fn the_previous_match_cannot_choose_the_guard_view() {
    alternative(I95GUARDED, 4);
    inspect("guarded_start", I95GUARDED, |doc| {
        let mark = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|s| s.starts_with("n@L4:dot:borrow#"))
            })
            .unwrap();
        for key in [replay::TEXT, replay::BRIEF] {
            let contents = mark.attribute(key).unwrap();
            let (ok, err) = contents
                .split_once("With the second pattern, ")
                .expect(contents);
            assert!(
                ok.starts_with("With the first pattern, ")
                    && ok.contains("Ok part of n")
                    && err.contains("Err part of n"),
                "{contents}"
            );
            assert!(!ok.contains("Err part") && !err.contains("Ok part"));
        }
    });
}
#[test]
fn guard_outcome_required_even_when_the_variant_is_clear() {
    alternative(I95CONTROL, 3);
}

fn mutable_guard(name: &str, src: &str) {
    // The issue and release of the compiler's shared view are real.
    // After is_empty, x.clear() fails E0596 inside the guard. The
    // identical operation compiles inside the arm.
    inspect(name, src, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            let begin = at(doc, "x@L3:dot:acquire+mutable_borrow+static_lend")
                .attribute(key)
                .unwrap();
            let call = at(doc, "x@L4:dot:static_lend+static_reacquire")
                .attribute(key)
                .unwrap();
            let limit = "You can’t change *x inside the guard.";
            assert!(
                begin.contains("mutable reference")
                    && begin.contains("reassign")
                    && begin.contains(limit),
                "{begin}"
            );
            assert!(
                call.contains("immutable borrow of x ends")
                    || call.contains("Immutable borrow of x ends"),
                "{call}"
            );
            assert!(
                call.contains("is_empty")
                    && call.contains("immutable borrow of *x ends")
                    && call.contains(limit),
                "{call}"
            );
        }
    });
}
#[test]
fn guard_forbids_writes_after_the_last_short_use() {
    mutable_guard("matchmut", MATCHMUT);
}
#[test]
fn guard_also_freezes_a_mutably_borrowed_variant_field() {
    mutable_guard("freeze", FREEZE);
}

fn message(name: &str, src: &str) {
    // assert_ne! branches on equality, with the message and diverging
    // report on true. The later move only runs on normal continuation.
    inspect(name, src, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            for tail in ["@L2:dot:move", ">drop@L2:arrow:move"] {
                let msg = at(doc, &format!("s{tail}")).attribute(key).unwrap();
                let next = at(doc, &format!("s{}", tail.replace("L2", "L3")))
                    .attribute(key)
                    .unwrap();
                assert!(
                    msg.starts_with("If assert_ne! finds equal values, ") && msg.contains("drop"),
                    "{msg}"
                );
                assert!(
                    next.starts_with("If assert_ne! finds unequal values, ")
                        && next.contains("drop")
                        && !next.contains("comparison")
                        && !next.contains("fails")
                        && !next.starts_with("On this path"),
                    "{next}"
                );
            }
        }
    })
}
#[test]
fn equality_inside_assert_ne_has_the_opposite_sense() {
    message("assertne3", ASSERTNE3);
}
#[test]
fn equality_method_inside_assert_ne_also_selects_the_message() {
    message("assertne", ASSERTNE);
}

const MATCHMUT: &str = r#"pub fn f(mut a: String, b: bool) {
    match a {
        ref mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#;

const FREEZE: &str = r#"pub fn f(mut a: Option<String>, b: bool) {
    match a {
        Some(ref mut x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#;

const I95GUARDED: &str = r#"fn guard(n: Result<i32, i32>) {
    match n { Ok(_) => (), Err(_) => () }
    match n {
        Ok(k) | Err(k) if k > 0 => println!("{}", k),
        _ => println!("other"),
    }
}
"#;

const I95CONTROL: &str = r#"fn guard(n: Result<i32, i32>) {
    match n {
        Ok(k) | Err(k) if k > 0 => println!("{}", k),
        _ => println!("other"),
    }
}
"#;

const ASSERTNE3: &str = r#"pub fn f(a: i32, b: i32, s: String) {
    assert_ne!(a, b, "{}", { drop(s); 1 });
    drop(s);
}
"#;

const ASSERTNE: &str = r#"pub fn f(a: String, b: String, s: String) {
    assert_ne!(a, b, "{}", { drop(s); 1 });
    drop(s);
}
"#;

// bb3[1] is the guard reference into Some. bb3[6] reborrows
// through that view. The two exits from bb7[2] are distinct:
// only bb8[4] moves the &mut String out of the payload.
#[test]
fn a_projected_reference_is_only_taken_when_the_guard_commits() {
    inspect("freezemut", FREEZEMUT, |doc| {
        let attempt = at(doc, "a@L3-4:branch_line:partial_privilege");
        assert_eq!(attempt.attribute("data-rv-leg"), Some("6.0"));
        let release = at(doc, "a@L3:dot:conditional_release");
        for key in [replay::TEXT, replay::BRIEF] {
            let words = attempt.attribute(key).unwrap();
            assert!(
                words.contains("Some part of a")
                    && words.contains("for x")
                    && words.contains("reassignment"),
                "{words}"
            );
            let denied = release.attribute(key).unwrap();
            assert!(
                denied.contains("ends") && !denied.contains("reassignment"),
                "{denied}"
            );
            for mark in ["a@L6:dot:static_reacquire+move", "a@L10:dot:branch_join"] {
                let content = at(doc, mark).attribute(key).unwrap();
                assert!(
                    content.starts_with("If the guard succeeds, ")
                        && content.contains("Some part of a"),
                    "{content}"
                );
            }
        }
    });
}
const FREEZEMUT: &str = r#"pub fn f(mut a: Option<&mut String>, b: bool) {
    match a {
        Some(x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#;

// The failing arm still has normal successors. bb1's Clone returns
// in _12, bb2 reads that temporary, bb3 drops it before bb4. bb9
// is a cleanup, separate from the ordinary drop tested here.
#[test]
fn a_written_clone_drops_before_finishing_the_message() {
    inspect("assert_temp", ASSERT_TEMP, |doc| {
        let s = at(doc, "s@L3:dot:static_lend+static_reacquire");
        let tmp = at(doc, "(temporary)@L3:dot:acquire+temporary_drop");
        for key in [replay::TEXT, replay::BRIEF] {
            let end = s.attribute(key).unwrap();
            assert!(
                end.starts_with("When assert! evaluates its message, ")
                    && end.contains("immutable borrow of s ends")
                    && end.contains("clone"),
                "{end}"
            );
            let drop = tmp.attribute(key).unwrap();
            assert!(
                drop.starts_with("When assert! evaluates its message, ")
                    && drop.contains("drop")
                    && drop.contains("temporary"),
                "{drop}"
            );
        }
    });
}
// bb1[9] and bb1[10] borrow x and call len respectively.
#[test]
fn method_borrows_the_message_local_before_returning_its_value() {
    inspect("assertguard", ASSERTGUARD, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            let text = at(doc, "len>@L4:fn:call").attribute(key).unwrap();
            let (begin, end) = text.split_once("immutable borrow of x ends").expect(text);
            assert!(
                begin.contains("message")
                    && begin.contains("len")
                    && begin.contains("x")
                    && end.contains("len")
                    && (end.ends_with("n receives the value returned by len.")
                        || end.ends_with("n gets len’s result.")),
                "{text}"
            );
        }
    });
}
// bb1[6] creates r. bb1[10..11] reborrow and activate for clear.
// bb2[3..4] borrow for len, then both loans leave their regions
// on the normal edge. Formatting uses _10, not s, starting in bb3.
#[test]
fn the_two_written_methods_are_distinct_from_the_formatter() {
    inspect("assert2", ASSERT2, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            let first = at(doc, "clear>@L4:fn:call").attribute(key).unwrap();
            let call = if key == replay::TEXT {
                "clear borrows *r mutably until the call returns."
            } else {
                "mutable borrow of *r for clear until return."
            };
            assert_eq!(first, format!("When assert! evaluates its message, {call}"));
            let after = at(doc, "s@L5:dot:mutable_reacquire")
                .attribute(key)
                .unwrap();
            assert!(
                after.starts_with("When assert! evaluates its message, ")
                    && after.contains("len")
                    && after.contains("mutable borrow of s created for r ends")
                    && after.contains("immutable borrow of *r ends")
                    && !after.contains("panic")
                    && !after.contains("formatting"),
                "{after}"
            );
        }
    });
}
// _9 = &(*_6), passed to std::mem::drop::<&String>. This
// unindexed reborrow ends at bb4[0], before selection by b.
#[test]
fn dropping_a_reference_in_a_guard_leaves_the_payload_in_place() {
    inspect("gref", GREF, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            let t = at(doc, "t@L3:dot:static_lend").attribute(key).unwrap();
            assert!(
                t.contains("guard")
                    && t.contains("L4")
                    && t.contains("reassignment")
                    && t.ends_with("On L4, drop borrows x immutably until return.")
                    && !t.contains("moved"),
                "{t}"
            );
        }
    });
}
const ASSERT_TEMP: &str = r#"pub fn f(s: String, ok: bool) {
    assert!(ok, "{}", {
        let n = s.clone().len();
        n
    });
    drop(s);
}
"#;
const ASSERTGUARD: &str = r#"pub fn f(s: String, ok: bool) {
    assert!(ok, "{}", {
        let x = s;
        let n = x.len();
        n
    });
    drop(s);
}
"#;
const ASSERT2: &str = r#"pub fn f(mut s: String, ok: bool) {
    assert!(ok, "bad {}", {
        let r = &mut s;
        r.clear();
        r.len()
    });
    drop(s);
}
"#;
const GREF: &str = r#"pub fn f(t: Option<String>, b: bool) {
    match t {
        Some(x) if {
            drop(&x);
            b
        } => drop(x),
        _ => (),
    }
}
"#;
