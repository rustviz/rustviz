//! The displayed reference, its referent and a value saved through
//! it can all have different last uses.
use super::{
    replay,
    review_paths::{at, inspect},
    scope_conditions::probe,
    Document,
};

const SHIP: &str = r#"struct Ship {
    captain: Option<String>,
}
impl Ship {
    fn rename(&mut self) {
        if let Some(name) = self.captain.as_mut() {
            name.push('!');
        }
    }
}
fn main() {
    let mut s = Ship { captain: Some(String::from("Ada")) };
    s.rename();
}"#;
const SLICE: &str = r#"fn bump(values: &mut [i32]) {
    if let [first, ..] = values {
        *first += 1;
        *first += 2;
    }
}

fn main() {
    let mut nums = [1, 2, 3];
    bump(&mut nums);
    println!("{nums:?}");
}"#;

fn dotted(doc: &Document<'_>, id: &str, full: &str, short: &str, bends: bool) {
    let root = format!("{id}:branch_line:revoked_privilege");
    let mut pieces = vec!["", "/side1", "/side2"];
    if bends {
        pieces.extend(["#2", "#2/side1", "#2/side2", "/bevel1", "/bevel2"]);
    }
    let mut ink = 0;
    let token = at(doc, &root).attribute("data-rv-mark").unwrap();
    for part in pieces {
        let key = format!("{root}{part}");
        let n = at(doc, &key);
        assert_eq!(n.attribute("data-rv-mark"), Some(token), "{key}");
        assert_eq!(
            n.attribute("data-rv-state"),
            Some("revoked_privilege"),
            "{key}"
        );
        assert_eq!(n.attribute(replay::TEXT), Some(full), "{key}");
        assert_eq!(n.attribute(replay::BRIEF), Some(short), "{key}");
        if part.contains('/') {
            let hit = n.first_element_child().unwrap();
            assert!(hit.has_tag_name("path"), "{key}");
            assert!(hit
                .attribute("style")
                .unwrap()
                .contains("pointer-events:stroke"));
            assert_eq!(
                n.children()
                    .filter(|c| c.attribute("class") == Some("lent"))
                    .count(),
                usize::from(part.ends_with("side1")),
                "{key}"
            );
        } else {
            assert!(n.has_tag_name("polygon"));
        }
        for line in n.descendants().filter(|n| n.has_tag_name("line")) {
            assert_eq!(line.attribute("class"), Some("lent"));
            assert!(line
                .attribute("style")
                .unwrap()
                .contains("pointer-events:none"));
            ink += 1;
        }
    }
    assert_eq!(ink, if bends { 2 } else { 1 });
    let old = format!("{id}:branch_line:full_privilege");
    assert!(!doc.descendants().any(|n| n
        .attribute("data-rv-id")
        .is_some_and(|s| s.starts_with(&old))));
}

#[test]
fn a_field_reborrow_is_active_on_both_sides_of_the_turn() {
    let edit = |op: &str| SHIP.replace("name.push", &format!("{op} name.push"));
    probe(&edit("let _ = &self.captain;"), Some("E0502"));
    probe(&edit("let _ = &*self;"), Some("E0502"));
    probe(&edit("let _ = &*name;"), None);
    inspect("field_turn", SHIP, |doc| {
        dotted(doc, "self@L6-7",
            "self holds a mutable reference here. While self.captain is mutably borrowed, you can’t use self.captain through self or borrow the whole target.",
            "self holds a mutable reference. Mutable borrow of self.captain. No use of self.captain through self or borrow of the whole target.", true);
        let other = at(doc, "self@L6-8:branch_line:full_privilege_gray");
        assert_eq!(
            other.attribute(replay::TEXT),
            Some("This path skips the if body.")
        );
    });
}

#[test]
fn a_slice_element_is_exclusive_until_the_last_write() {
    let edit = |op: &str| SLICE.replace("*first += 2;", &format!("{op} *first += 2;"));
    probe(&edit("let _ = &*values;"), Some("E0502"));
    probe(&edit("let _ = &*first;"), None);
    probe(
        &SLICE.replace("*first += 2;", "*first += 2; let _ = &*values;"),
        None,
    );
    inspect("slice_line", SLICE, |doc| {
        dotted(doc, "values@L2-4",
            "values holds a mutable reference here. While (*values)[0] is borrowed mutably, you can’t use values as a whole.",
            "(*values)[0] borrowed mutably. You can’t use values as a whole during this borrow.", false)
    });
}

#[test]
fn the_value_saved_on_one_arm_cannot_outlive_the_move() {
    for (case, src, row, end) in [
        (
            "after_break",
            r#"fn main() {
    let words = vec![String::from("a"), String::from("b")];
    let mut found = None;
    for word in &words {
        if word == "b" {
            found = Some(word);
            break;
        }
    }
    if let Some(word) = found {
        println!("{word}");
    }
    drop(words);
}"#,
            13,
            14,
        ),
        (
            "after_if",
            r#"fn main() {
    let words = vec![String::from("a")];
    let mut found = None;
    if words.len() > 0 {
        found = Some(&words[0]);
    }
    println!("{found:?}");
    drop(words);
}"#,
            8,
            9,
        ),
    ] {
        probe(
            &src.replace("drop(words);", "let _ = &found; drop(words);"),
            None,
        );
        probe(
            &src.replace("drop(words);", "drop(words); let _ = &found;"),
            Some("E0505"),
        );
        inspect(case, src, |doc| {
            let n = at(doc, &format!("found@L{row}-{end}:line:full_privilege"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let text = n.attribute(attr).unwrap();
                assert!(
                    text.contains(&format!(
                        "You can’t use this value of found after the move on L{row}."
                    )),
                    "{text}"
                );
                assert!(text.contains("keep words immutably borrowed"), "{text}");
                assert!(text.split_whitespace().count() <= 25);
            }
        });
    }
}

#[test]
fn the_none_arm_replaces_an_empty_field() {
    inspect(
        "refill_field",
        r#"struct Player {
    weapon: Option<String>,
}
impl Player {
    fn upgrade(&mut self) {
        match &mut self.weapon {
            Some(w) => {
                w.push('!');
            }
            None => self.weapon = Some(String::from("stick")),
        }
    }
}
fn main() {
    let mut hero = Player { weapon: None };
    hero.upgrade();
}"#,
        |doc| {
            let n = at(
                doc,
                "self.weapon@L10:dot:mutable_reacquire+owner_drop_at_reassign+acquire",
            );
            assert!(!notched(n));
            assert!(n
                .attribute(replay::TEXT)
                .unwrap()
                .contains("It held None, so there is nothing to drop."));
            assert!(n
                .attribute(replay::BRIEF)
                .unwrap()
                .contains("Nothing to drop in None."));
        },
    );
}

fn notched(n: roxmltree::Node<'_, '_>) -> bool {
    n.descendants().any(|v| {
        v.attribute("style")
            .is_some_and(|s| s.contains("--rv-drop-notch"))
    })
}

#[test]
fn a_shared_dot_does_not_promise_destruction_on_the_empty_arm() {
    for (file, src, marks) in [
        (
            "if_empty",
            include_str!(
                "../../../rustviz-plugin/tests/edition2024/temporary_drop_if_let_no_else.rs"
            ),
            &[
                "(temporary)@L16:dot:temporary_drop",
                "(temporary_3)@L20:dot:temporary_drop",
                "(temporary_5)@L28:dot:temporary_drop",
            ][..],
        ),
        (
            "chain_empty",
            include_str!(
                "../../../rustviz-plugin/tests/edition2024/temporary_let_chain_scrutinee.rs"
            ),
            &["(temporary)@L18:dot:temporary_drop"][..],
        ),
        (
            "scrutinee_empty",
            include_str!("../../../rustviz-plugin/tests/scrutinee_temp_wording_794.rs"),
            &["(temporary)@b5_p2@L26:dot:temporary_drop"][..],
        ),
        (
            "while_empty",
            include_str!("../../../rustviz-plugin/tests/temporary_drop_if_while_for.rs"),
            &[
                "(temporary_2)@L15:dot:temporary_drop",
                "(temporary_4)@L27:dot:branch_join+temporary_drop",
            ][..],
        ),
    ] {
        inspect(file, src, |doc| {
            for &id in marks {
                let n = at(doc, id);
                assert!(!notched(n), "{id}");
                let full = n.attribute(replay::TEXT).unwrap();
                let brief = n.attribute(replay::BRIEF).unwrap();
                assert!(
                    full.contains("holds None, so there is nothing to drop."),
                    "{id} {full}"
                );
                assert!(brief.contains("nothing to drop in None."), "{id} {brief}");
                assert_eq!(
                    full.matches("Rust drops this temporary").count(),
                    1,
                    "{id} {full}"
                );
                assert_eq!(
                    brief.matches("this temporary dropped").count(),
                    1,
                    "{id} {brief}"
                );
            }
            if file == "if_empty" {
                // The other slot on this very row is the Vec passed to
                // pop. A None result tells us nothing about its drop.
                let vec = at(doc, "(temporary_2)@L16:dot:temporary_drop");
                assert!(notched(vec));
                assert_eq!(
                    vec.attribute(replay::TEXT)
                        .unwrap()
                        .matches("Rust drops this temporary")
                        .count(),
                    2
                );
            }
        });
    }
}

#[test]
fn the_shared_loop_exit_keeps_the_err_caption_and_the_empty_break() {
    inspect(
        "loop_exit",
        include_str!("../../../rustviz-plugin/tests/scrutinee_temp_split_1386.rs"),
        |doc| {
            let n = at(
                doc,
                "(temporary)@b24_p11@L134:dot:temporary_drop+branch_join",
            );
            assert!(!notched(n));
            for att in [replay::TEXT, replay::BRIEF] {
                let text = n.attribute(att).unwrap();
                assert!(text.contains("After the loop ends on Err"), "{text}");
                assert!(!text.contains(" on Ok"), "{text}");
            }
        },
    );
}

#[test]
fn a_comparison_call_in_a_loop_guard_keeps_both_exits() {
    let source = r#"fn run(items: &[(i32, i32)], ok: bool) -> i32 {
    let mut val = 0;
    for item in items {
        val += match item {
            (x, y) if ok && x > y => x,
            (_, y) => y,
        };
    }
    val
}"#;
    for (name, op) in [("ordered", ">"), ("equal", "=="), ("reversed", "<=")] {
        let test = format!("x {op} y");
        let src = source.replace("x > y", &test);
        inspect(name, &src, |doc| {
            let n = at(doc, "item.0@L5:dot:static_lend+static_reacquire");
            for attr in [replay::TEXT, replay::BRIEF] {
                let s = n
                    .attribute(attr)
                    .unwrap()
                    .replace("&gt;", ">")
                    .replace("&lt;", "<");
                assert!(s.contains("On each pass where ok is false,"), "{s}");
                assert!(
                    s.contains(&format!("When ok is true and ({test}) is false,")),
                    "{s}"
                );
                assert_eq!(
                    s.matches("borrow of item.0 created for x ends").count(),
                    2,
                    "{s}"
                );
            }
        });
    }
}

#[test]
fn the_outer_false_edge_includes_the_else_if_test() {
    let source = r#"fn main() {
    let kind = "boat";
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else if kind == "bike" {
        engine = String::from("legs");
    } else {
        println!("unknown");
        return;
    }
    println!("{engine}");
}"#;
    probe(
        &source.replace("println!(\"unknown\");", "let _ = &engine;"),
        Some("E0381"),
    );
    inspect("else_if_return", source, |doc| {
        // The outer true edge bypasses the bike test itself. The
        // middle arm took that test and skips only the returning else.
        let mut seen = [false; 4];
        for n in doc.descendants().filter(|n| {
            n.attribute("data-rv-kind") == Some("branch_line")
                && n.attribute("data-rv-var") == Some("engine")
        }) {
            let span = (n.attribute("data-rv-line"), n.attribute("data-rv-line-end"));
            let (i, leg, words) = match span {
                (Some("6"), Some("11")) => (0, "11.0", "This path skips the else if test and its branches."),
                (Some("7"), Some("8")) => (1, "11.1", "engine owns its String."),
                (Some("8"), Some("10")) => (2, "11.1/28.0", "This path skips the else branch."),
                (Some("10"), Some("11")) => (3, "11.1/28.0", "This path skips the else branch."),
                _ => {
                    for attr in [replay::TEXT, replay::BRIEF] {
                        if let Some(s) = n.attribute(attr) {
                            assert!(!s.contains("skips the else branch"), "{s}");
                            assert!(!s.contains("in the else branch"), "{s}");
                        }
                    }
                    continue;
                }
            };
            if let Some(actual) = n.attribute("data-rv-leg") {
                assert_eq!(actual, leg);
                seen[i] = true;
            }
            for attr in [replay::TEXT, replay::BRIEF] {
                assert_eq!(n.attribute(attr), Some(words), "{span:?} {attr}");
            }
        }
        assert_eq!(seen, [true; 4]);
    });
}

#[test]
fn the_method_owns_the_value_returned_by_take() {
    inspect(
        "take_receiver",
        r#"fn main() {
    let mut slot = Some(String::from("cat"));
    let pet = slot.take().unwrap();
    println!("{pet} {slot:?}");
}"#,
        |doc| {
            let call = at(doc, "slot@L3:call:pass_by_mutable_reference");
            for attr in [replay::TEXT, replay::BRIEF] {
                assert_eq!(
                    call.attribute(attr),
                    Some("unwrap takes ownership of the value take returned.")
                );
            }
        },
    );
}

#[test]
fn an_assignment_from_a_match_installs_its_result_at_the_close() {
    let src = r#"fn main() {
    let mut slot = Some(String::from("a"));
    slot = match slot {
        Some(text) => Some(text + "b"),
        None => None,
    };
    println!("{slot:?}");
}"#;
    let d = tempfile::tempdir().unwrap();
    let (svg, log) = super::render_source(d.path(), "install_slot", src, true);
    let doc = Document::parse(&svg).unwrap();
    let records = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    let first = at(&doc, "slot@L3:dot:branch");
    let last = at(&doc, "slot@L6:dot:acquire+branch_join+reassign_no_drop");
    for attr in [replay::TEXT, replay::BRIEF] {
        assert!(!first
            .attribute(attr)
            .unwrap_or_default()
            .contains("holds an Option"));
        assert!(last.attribute(attr).unwrap().contains("holds an Option"));
    }
    let mut bad = records.clone();
    let store = bad
        .iter_mut()
        .find(|q| q["match_write"] == serde_json::json!([3, 6]))
        .unwrap();
    assert_eq!(store["fact"]["kind"], "Store");
    assert_eq!(store["delivery"], "bb11[0]");
    assert_eq!(store["mark"], last.attribute("data-rv-id").unwrap());
    // Mutate both copies. Record equality alone cannot reject this.
    store["match_write"][1] = serde_json::json!(3);
    assert!(replay::audit(&doc, &svg, &bad, &bad).is_err());
}

#[test]
fn arm_specific_contents_arrive_on_the_same_dot_as_the_destination() {
    inspect(
        "install_parts",
        r#"fn main() {
    let names = vec![String::from("Bo"), String::from("Cy")];
    let mut best: Option<String> = None;
    for name in names {
        best = match best {
            None => Some(name),
            keep => keep,
        };
    }
    println!("{best:?}");
}"#,
        |doc| {
            let first = at(doc, "best@L5:dot:branch");
            let last = at(doc, "best@L8:dot:acquire+branch_join+reassign_no_drop");
            for attr in [replay::TEXT, replay::BRIEF] {
                let earlier = first.attribute(attr).unwrap_or_default();
                let later = last.attribute(attr).unwrap();
                let join = if attr == replay::TEXT {
                    "At the join, only some paths bring an initialized best to this assignment."
                } else {
                    "At the join, best may be uninitialized before assignment."
                };
                assert!(later.starts_with(join), "{later}");
                for from in ["moved from name", "moved from keep"] {
                    assert!(!earlier.contains(from), "{earlier}");
                    assert!(later.contains(from), "{later}");
                }
            }
        },
    );
}

#[test]
fn both_written_questions_end_the_same_parameter() {
    let src = r#"fn run(a: bool, b: bool, x: Option<Vec<u8>>, y: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let pair = (y?, x?);
    if !b {
        drop(pair.0);
    }
    Some(pair.1)
}"#;
    for (operands, heading) in [("y?, x?", "y? or x?"), ("x?, y?", "x? or y?")] {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = super::render_source(
            d.path(),
            "both_questions",
            &src.replace("y?, x?", operands),
            true,
        );
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        for who in ["a", "b"] {
            let mark = format!("{who}@L2:dot:exit_path_scope_end");
            let n = at(&doc, &mark);
            let words = format!("When {heading} takes the early exit, {who} goes out of scope.");
            for attr in [replay::TEXT, replay::BRIEF] {
                assert_eq!(n.attribute(attr), Some(words.as_str()));
            }
            for key in ["site", "departure", "anchor", "trigger"] {
                let mut bad = records.clone();
                let q = &mut bad.iter_mut().find(|p| p["mark"] == mark).unwrap()["bound_exit"];
                let other = &q["other"];
                assert_ne!(q[key], other[key]);
                assert_eq!(q["end"], other["end"]);
                q["other"][key] = q[key].clone();
                assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{key}");
            }
        }
    }
}

#[test]
fn the_return_dot_for_both_let_else_arms_says_either() {
    inspect(
        "two_returns",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1712_two_letelse_one_line.rs"),
        |doc| {
            let n = at(doc, "o@L3:dot:duplicate+exit_path_scope_end");
            for a in [replay::TEXT, replay::BRIEF] {
                let text = n.attribute(a).unwrap_or_default();
                assert!(
                    text.contains("On either return, o goes out of scope."),
                    "{text}"
                );
                assert!(!text.contains("On this return"), "{text}");
            }
        },
    );
}

#[test]
fn a_move_after_a_successful_question_names_the_inner_choice() {
    let src = r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if !c { drop(s); }
        Some(1)
    } else {
        None
    }
}"#;
    for (op, take, skip) in [
        ("!c", "c is false", "c is true"),
        ("c", "c is true", "c is false"),
    ] {
        let src = src.replace("!c", op);
        probe(
            &src.replace("drop(s);", "drop(s); let _ = &s;"),
            Some("E0382"),
        );
        probe(
            &src.replace("drop(s); }", "drop(s); } else { let _ = &s; }"),
            None,
        );
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = super::render_source(d.path(), "conditional_inner_move", &src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let mark = "s@L3:dot:move+branch_join";
        let n = at(&doc, mark);
        for attr in [replay::TEXT, replay::BRIEF] {
            let text = n.attribute(attr).unwrap();
            assert!(
                text.starts_with(&format!("When b? is true and {take}, ")),
                "{text}"
            );
            assert!(text.contains("moved into drop"), "{text}");
            assert!(
                !text.contains(skip) && !text.contains("On this path"),
                "{text}"
            );
        }
        let mut bad = records.clone();
        let r = bad.iter_mut().find(|p| p["mark"] == mark).unwrap();
        let guard = &mut r["guarded_move"];
        assert_eq!(guard["value"], op == "c");
        guard["value"] = serde_json::json!(op != "c");
        assert!(replay::audit(&doc, &svg, &bad, &bad).is_err());
    }
}

#[test]
fn early_exit_witnesses_do_not_depend_on_the_contract_setting() {
    let src = include_str!("../../../rustviz-plugin/tests/book/x15_question_in_main_style.rs");
    let render = |census| {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = super::render_source(d.path(), "operator_end", src, census);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let n = at(&doc, "x@L5:dot:exit_path_scope_end");
        let handle = n.attribute("data-rv-mark").unwrap();
        assert!(!handle.contains(";m=;"), "{handle}");
        let id = n.attribute("data-rv-id").unwrap();
        let r = records.iter().find(|q| q["mark"] == id).unwrap();
        assert_eq!(r["bound_exit"]["kind"], "Question");
        assert_eq!(r["fact"]["place"]["name"], "x");
        let words = "When ? takes the early exit, x goes out of scope.";
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(n.attribute(attr), Some(words));
        }
        (
            handle.to_owned(),
            r["bound_exit"].clone(),
            r["fact"].clone(),
        )
    };
    assert_eq!(render(false), render(true));
}

#[test]
fn a_boolean_field_selects_the_last_direct_use_in_each_arm() {
    // The loop takes (*_14).0 in bb7[3]. Its switch goes to bb13 on
    // false, and bb9 reads (*_14).1 on true. In show the two targets
    // are bb5 (no further read) and bb1 (borrow of the second field).
    for (name, src, no, yes) in [
        (
            "iter_field",
            r#"struct Cell {
    alive: bool,
    age: u32,
}
fn main() {
    let cells = [Cell { alive: true, age: 3 }, Cell { alive: false, age: 4 }];
    for cell in &cells {
        if cell.alive {
            println!("{}", cell.age);
        }
    }
}
"#,
            "cell@L8:dot:last_use",
            "cell@L9:dot:hold_end",
        ),
        (
            "param_field",
            r#"struct Cell {
    alive: bool,
    age: u32,
}
fn show(cell: &Cell) {
    if cell.alive {
        println!("{}", cell.age);
    }
}
fn main() {
    show(&Cell { alive: true, age: 3 });
}
"#,
            "cell@L8:dot:hold_end",
            "cell@L7:dot:hold_end+static_reacquire",
        ),
    ] {
        inspect(name, src, |doc| {
            for (mark, value) in [(no, false), (yes, true)] {
                let dot = at(doc, mark);
                for attr in [replay::TEXT, replay::BRIEF] {
                    let words = dot.attribute(attr).unwrap();
                    if name == "param_field" && !value {
                        let expected = if attr == replay::TEXT {
                            "The arm taken when cell.alive is true uses cell directly, while the other arm skips that use."
                        } else {
                            "Direct use of cell when cell.alive is true. No such use when cell.alive is false."
                        };
                        assert_eq!(words, expected);
                        continue;
                    }
                    assert!(
                        words.contains(&format!("cell.alive is {value}")),
                        "{mark} {words}"
                    );
                    assert!(!words.contains("On this path"), "{mark} {words}");
                }
            }
        });
    }
}

const STATE: &str = r#"use std::mem;

enum State {
    Draft(String),
    Published(String),
    Empty,
}

fn publish(state: &mut State) {
    let old = mem::replace(state, State::Empty);
    *state = match old {
        State::Draft(text) => State::Published(text),
        other => other,
    };
}

fn main() {
    let mut post = State::Draft(String::from("hello"));
    publish(&mut post);
    if let State::Published(text) = &post {
        println!("{}", text);
    }
}"#;

#[test]
fn a_fieldless_replacement_survives_both_match_arms() {
    probe(STATE, None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = super::render_source(dir.path(), "state_install", STATE, true);
    let doc = Document::parse(&svg).unwrap();
    let records = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    let id = "state@L14:dot:acquire+hold_end+write_through_ref";
    let n = at(&doc, id);
    let full = n.attribute(replay::TEXT).unwrap();
    let brief = n.attribute(replay::BRIEF).unwrap();
    assert!(!notched(n), "{id}");
    assert!(
        full.contains("*state held Empty, so there is nothing to drop."),
        "{full}"
    );
    assert!(brief.contains("Nothing to drop in Empty."), "{brief}");
    for s in [full, brief] {
        assert!(
            s.contains("In the Draft arm,") && s.contains("In the other arm,"),
            "{s}"
        );
        assert!(
            !s.contains("gets a new value") && !s.contains("old value"),
            "{s}"
        );
    }
    let replaced = records
        .iter()
        .find(|r| r["mark"] == id && r["fact"]["kind"] == "Drop")
        .unwrap();
    assert_eq!(replaced["old_variant"], "Empty");
    assert_eq!(replaced["empty_replacement"], true);
    assert!(replaced["installed_before_write"].as_array().unwrap().len() >= 2);
    let writes = records
        .iter()
        .filter(|r| r["match_write"] == serde_json::json!([11, 14]))
        .collect::<Vec<_>>();
    assert_eq!(writes.len(), 2);
    assert!(writes
        .iter()
        .all(|r| r["mark"] == id && r["fact"]["kind"] == "Handoff"));
    assert!(!records
        .iter()
        .any(|r| r["mark"].as_str().unwrap().starts_with("state@L11:")
            && matches!(
                r["fact"]["kind"].as_str(),
                Some("Store" | "WriteThrough" | "Handoff")
            )));
}

#[test]
fn neither_possible_mutation_nor_nonempty_input_proves_an_empty_slot() {
    for (kind, body) in [
        ("yes", "edit(state);"),
        (
            "one_arm",
            "if matches!(old, State::Published(_)) { edit(state); }",
        ),
        (
            "before",
            "if matches!(old, State::Published(_)) { *state = State::Draft(String::new()); }",
        ),
    ] {
        let edited = STATE.replace(
            "    *state = match",
            &format!("    {body}\n    *state = match"),
        )
            + "\nfn edit(s: &mut State) { *s = State::Published(\"changed\".into()); }\n";
        probe(&edited, None);
        inspect(kind, &edited, |doc| {
            let n = at(doc, "state@L15:dot:acquire+hold_end+write_through_ref");
            let full = n.attribute(replay::TEXT).unwrap();
            let brief = n.attribute(replay::BRIEF).unwrap();
            assert!(
                full.contains(
                    "Rust drops the old resource in *state, if any, before replacing the value."
                ),
                "{full}"
            );
            assert!(
                brief.contains("Old resource in *state dropped, if any."),
                "{brief}"
            );
            for s in [full, brief] {
                assert!(
                    !s.contains("held Empty") && !s.contains("othing to drop"),
                    "{s}"
                );
            }
        });
    }
    let holding = STATE.replace(
        "replace(state, State::Empty)",
        "replace(state, State::Draft(String::from(\"keep\")))",
    );
    inspect("new_payload", &holding, |doc| {
        let n = at(doc, "state@L14:dot:acquire+hold_end+write_through_ref");
        for attr in [replay::TEXT, replay::BRIEF] {
            let s = n.attribute(attr).unwrap();
            assert!(
                !s.contains("held Empty") && !s.contains("othing to drop"),
                "{s}"
            );
        }
    });
}

#[test]
fn core_take_and_replace_agree_on_the_empty_option() {
    for (key, call) in [
        ("inherent", "slot.take()"),
        ("mem", "std::mem::take(slot)"),
        ("replace", "std::mem::replace(slot, None)"),
    ] {
        let src=format!("fn update(slot: &mut Option<String>) {{\n    let old = {call};\n    *slot = old;\n}}\n");
        inspect(key, &src, |doc| {
            let n = at(doc, "slot@L3:dot:acquire+hold_end+write_through_ref");
            assert!(!notched(n));
            let full = n.attribute(replay::TEXT).unwrap();
            let brief = n.attribute(replay::BRIEF).unwrap();
            assert!(
                full.contains("*slot held None, so there is nothing to drop."),
                "{full}"
            );
            assert!(brief.contains("Nothing to drop in None."), "{brief}");
        });
    }
}

#[test]
fn only_the_loop_arms_that_assign_report_a_new_payload() {
    let src = r#"enum Mode {
    Start,
    Work { task: String, left: u32 },
    Done(String),
}
fn main() {
    let mut mode = Mode::Start;
    let result = loop {
        mode = match mode {
            Mode::Start => Mode::Work { task: String::from("dig"), left: 2 },
            Mode::Work { task, left: 0 } => Mode::Done(task),
            Mode::Work { task, left } => Mode::Work { task, left: left - 1 },
            Mode::Done(task) => break task,
        };
    };
    println!("finished {result}");
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = super::render_source(dir.path(), "mode_assign", src, true);
    let doc = Document::parse(&svg).unwrap();
    let records = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    let id = "mode@L14:dot:acquire+branch_join+reassign_no_drop";
    let n = at(&doc, id);
    let opening = at(&doc, "mode@L9:dot:branch");
    for attr in [replay::TEXT, replay::BRIEF] {
        let s = n.attribute(attr).unwrap();
        for heading in [
            "In the Start arm,",
            "In the Mode::Work { task, left: 0 } arm,",
            "In the Mode::Work { task, left } arm,",
        ] {
            assert!(s.contains(heading), "{s}");
        }
        assert!(
            s.contains("holds a Mode.") && !s.contains("In the Done arm,"),
            "{s}"
        );
        assert!(!opening.attribute(attr).unwrap().contains("holds a Mode."));
    }
    let installs = records
        .iter()
        .filter(|q| q["match_write"] == serde_json::json!([9, 14]))
        .collect::<Vec<_>>();
    assert_eq!(installs.len(), 5);
    assert!(installs.iter().all(|q| q["mark"] == id));
    assert_eq!(
        installs
            .iter()
            .filter(|q| q["fact"]["kind"] == "Handoff")
            .count(),
        4
    );
    assert_eq!(
        installs
            .iter()
            .filter(|q| q["fact"]["kind"] == "Store")
            .count(),
        1
    );
}

#[test]
fn carried_and_single_enum_assignments_both_end_at_the_brace() {
    let carried = r#"enum Hand {
    Empty,
    Holding(String),
}
fn main() {
    let mut hand = Hand::Empty;
    for item in ["key", "lamp"] {
        hand = match hand {
            Hand::Empty => Hand::Holding(item.to_string()),
            Hand::Holding(old) => {
                println!("dropping {old}");
                Hand::Empty
            }
        };
    }
    if let Hand::Holding(item) = hand {
        println!("still holding {item}");
    }
}"#;
    let once = r#"enum Hand {
    Empty,
    Holding(String),
}
fn main() {
    let mut hand = Hand::Empty;
    hand = match hand {
        Hand::Empty => Hand::Holding(String::from("key")),
        Hand::Holding(old) => {
            println!("dropping {old}");
            Hand::Empty
        }
    };
    if let Hand::Holding(item) = hand {
        println!("{item}");
    }
}"#;
    for (title, source, start, id) in [
        (
            "loop",
            carried,
            8,
            "hand@L14:dot:acquire+branch_join+reassign_no_drop",
        ),
        (
            "once",
            once,
            7,
            "hand@L13:dot:acquire+branch_join+reassign_no_drop",
        ),
    ] {
        inspect(title, source, |doc| {
            let last = at(doc, id);
            for attr in [replay::TEXT, replay::BRIEF] {
                let s = last.attribute(attr).unwrap();
                if title == "loop" {
                    let join = if attr == replay::TEXT {
                        "At the join, only some paths bring an initialized hand to this assignment."
                    } else {
                        "At the join, hand may be uninitialized before assignment."
                    };
                    assert!(s.starts_with(join), "{s}");
                }
                assert!(
                    s.contains("holds a Hand.") && s.contains("destructor for hand."),
                    "{s}"
                );
                assert!(!doc.descendants().any(|n| n
                    .attribute("data-rv-id")
                    .is_some_and(|q| q.starts_with(&format!("hand@L{start}:")))
                    && n.attribute(attr)
                        .is_some_and(|t| t.contains("holds a Hand."))));
            }
        });
    }
}

fn check_words(doc: &Document<'_>, mark: &str, explain: &str, brief: &str) {
    let n = at(doc, mark);
    for (key, words) in [(replay::TEXT, explain), (replay::BRIEF, brief)] {
        assert_eq!(n.attribute(key), Some(words), "{mark}");
    }
}

#[test]
fn a_reservation_still_allows_the_shared_argument() {
    let src = include_str!("../../../rustviz-plugin/tests/reference_two_phase_reservation_1861.rs");
    probe(src, None);
    probe(
        &src.replacen("r.len()", "{ r.clear(); r.len() }", 1),
        Some("E0499"),
    );
    inspect("receiver_read", src, |doc| {
        for gap in ["4-5", "5-6"] {
            check_words(doc, &format!("r@b3_p0@L{gap}:line:partial_privilege"),
                "L4 reserves a mutable borrow of *r. Until the call starts, you can read *r, but you can’t change it or borrow it mutably.",
                "L4 reserves a mutable borrow of *r. Read only until the call starts.");
        }
        check_words(doc, "r@b4_p1@L11-12:line:partial_privilege",
            "L11 reserves a mutable borrow of **r. Here you can read **r, but you can’t change it or borrow it mutably.",
            "L11 reserves a mutable borrow of **r. Read only here.");
    });
}

#[test]
fn the_reassigned_receiver_is_free_before_activation() {
    let src = include_str!("../../../rustviz-plugin/tests/nrfix2_twophase_repoint.rs");
    probe(src, None);
    probe(
        &src.replace("let n = m.len();", "m.clear(); let n = m.len();"),
        Some("E0499"),
    );
    inspect("repoint_in_argument", src, |doc| {
        for gap in ["34-35", "35-36"] {
            check_words(doc, &format!("m@L{gap}:line:partial_privilege"),
                "L34 reserves a mutable borrow of *m. Here you can read *m, but you can’t change it or borrow it mutably.",
                "L34 reserves a mutable borrow of *m. Read only here.");
        }
        check_words(
            doc,
            "m@L36-37:line:full_privilege",
            "m holds a mutable reference here.",
            "m holds a mutable reference.",
        );
    });
}

#[test]
fn a_fork_with_two_access_states_never_denies_both() {
    let src =
        include_str!("../../../rustviz-plugin/tests/shapes/str8_loop_repoint_bottom_read_top.rs");
    inspect("separate_legs", src, |doc| {
        for side in ["", "/line"] {
            check_words(
                doc,
                &format!("r@b6_p1@L26:branch_line:revoked_privilege{side}"),
                "This line tracks r.",
                "This line tracks r.",
            );
            check_words(
                doc,
                &format!("r@b6_p1@L28-29:branch_line:revoked_privilege{side}"),
                "*r is mutably borrowed. You can’t use it directly here.",
                "No direct access to *r.",
            );
        }
    });
}

#[test]
fn a_mutably_borrowed_payload_names_its_variant() {
    let src = include_str!("../../../rustviz-plugin/tests/vfix2_tree_insert_cursor.rs");
    inspect("payload_contact", src, |doc| {
        for side in ["", "/line"] {
            check_words(doc, &format!("slot@L11-12:branch_line:revoked_privilege{side}"),
                "The value inside *slot’s Some is mutably borrowed. You can’t use it directly here.",
                "No direct access to the value inside *slot’s Some.");
        }
    });
}

#[test]
fn a_sibling_return_cannot_weaken_the_two_loans_after_the_join() {
    let src = include_str!("../../../rustviz-plugin/tests/mixed_stored_loans_exit_1884.rs");
    let insert = |stmt: &str| src.replace("    println!", &format!("    {stmt}\n    println!"));
    probe(&insert("let _ = &pair.0;"), Some("E0502"));
    probe(&insert("let _ = &pair.0[0].0;"), None);
    probe(&insert("let _ = &pair.0[0].1;"), Some("E0502"));
    inspect("continuing_parent", src, |doc| {
        let m = at(doc, "pair@b4_p1.0@L18-19:line:revoked_privilege");
        for key in [replay::TEXT, replay::BRIEF] {
            let words = m.attribute(key).unwrap();
            let expected = if key == replay::TEXT {
                "pair.0[…].0 is borrowed immutably and pair.0[…].1 mutably. While both borrows last, you can’t use pair.0 as a whole."
            } else {
                "pair.0[…].0 borrowed immutably, pair.0[…].1 mutably. pair.0 can’t be used as a whole."
            };
            assert_eq!(words, expected);
        }
    });
}

// A receiver binding still holds its reference while calling a
// method on one field prevents a read of the whole target. Check
// the exact interval and, in the if-let, both strokes at the turn.
fn check_self_gap(
    name: &str,
    src: &str,
    field: &str,
    gap: &str,
    allowed: &str,
    denied: &str,
) {
    for (spot, error) in [(allowed, None), (denied, Some("E0502"))] {
        assert_eq!(src.matches(spot).count(), 1);
        for read in ["&self", "&*self"] {
            let edit = format!("let _ = {read}; {spot}");
            probe(&src.replace(spot, &edit), error);
        }
    }
    inspect(name, src, |doc| {
        let mut parts = vec![""];
        if gap.contains("branch_line") {
            parts.extend(["#2", "/side1", "/side2", "#2/side1", "#2/side2"]);
        }
        for suffix in parts {
            let id = format!("self@{gap}:revoked_privilege{suffix}");
            let n = at(doc, &id);
            super::review_intervals::dotted_field(n);
            let full = n.attribute(replay::TEXT).unwrap();
            let brief = n.attribute(replay::BRIEF).unwrap();
            for s in [full, brief] {
                assert!(s.starts_with("self holds a mutable reference"), "{id} {s}");
                assert!(s.contains(&format!("self.{field} through self")), "{id} {s}");
                assert!(s.contains("borrow of the whole target") || s.contains("borrow the whole target"), "{id} {s}");
            }
            assert!(full.contains(&format!("While self.{field} is mutably borrowed")), "{full}");
            assert!(brief.contains(&format!("Mutable borrow of self.{field}.")), "{brief}");
        }
    });
}

#[test]
fn self_gap_after_the_other_branch_returns() {
    check_self_gap(
        "self_at_early_return",
        include_str!("../../../rustviz-plugin/tests/learner/methods_borrow_through_self_held.rs"),
        "cells",
        "L11-12:line",
        "self.moves +=",
        "*cell +=",
    );
}

#[test]
fn self_gap_on_the_some_branch_only() {
    let src = include_str!("../../../rustviz-plugin/tests/learner/option_as_mut_field.rs");
    probe(&src.replace("self.captain =", "let _ = &self; self.captain ="), None);
    check_self_gap(
        "self_at_some",
        src,
        "captain",
        "L7-8:branch_line",
        "self.wins +=",
        "name.insert_str",
    );
}

#[test]
fn self_gap_while_the_option_is_kept() {
    check_self_gap(
        "self_at_note",
        include_str!("../../../rustviz-plugin/tests/learner/option_as_mut_kept.rs"),
        "note",
        "L7-8:line",
        "self.text.push_str",
        "if let Some(n)",
    );
}

#[test]
fn self_gap_on_returning_a_mutable_reference() {
    check_self_gap(
        "self_return_mut",
        include_str!("../../../rustviz-plugin/tests/learner/option_get_or_insert_returned.rs"),
        "cache",
        "L6-9:line",
        "let html =",
        "html.push",
    );
}

#[test]
fn self_gap_on_returning_a_shared_reference() {
    let src = include_str!("../../../rustviz-plugin/tests/learner/option_get_or_insert_with.rs");
    let tail = r#"self.value.get_or_insert_with(|| String::from("computed"))"#;
    assert_eq!(src.matches(tail).count(), 1);
    for read in ["&self", "&*self"] {
        let edit = format!("let result = {tail}; let _ = {read}; result");
        probe(&src.replace(tail, &edit), Some("E0502"));
    }
    // Preserve the tail expression in the unedited diagram.
    probe(&src.replace(tail, &format!("let _ = &self; {tail}")), None);
    inspect("self_return_shared", src, |doc| {
        let n = at(doc, "self@L10-11:line:revoked_privilege");
        super::review_intervals::dotted_field(n);
        let explain = n.attribute(replay::TEXT).unwrap();
        let brief = n.attribute(replay::BRIEF).unwrap();
        assert!(explain.contains("While self.value is mutably borrowed"), "{explain}");
        assert!(brief.contains("Mutable borrow of self.value."), "{brief}");
        for s in [explain, brief] {
            assert!(s.contains("self.value through self"), "{s}");
            assert!(s.contains("whole target"), "{s}");
        }
    });
}

#[test]
fn a_field_reborrow_reaches_the_continue_bar() {
    let src = include_str!("../../../rustviz-plugin/tests/learner/vecs_finish_first_match.rs");
    let edit = |op: &str| src.replace("continue;", &format!("{op} continue;"));
    probe(&edit("let _ = &self.tasks;"), Some("E0502"));
    probe(&edit("let _ = &*self;"), Some("E0502"));
    probe(&edit("let _ = &*task;"), None);
    inspect("field_at_continue", src, |doc| {
        let bar = doc.descendants().find(|n| {
            n.attribute("data-rv-label") == Some("self")
                && n.attribute("data-rv-kind") == Some("stop_bar")
                && n.attribute("data-rv-line") == Some("16")
                && n.has_tag_name("line")
        }).unwrap();
        let holder = bar.attribute("data-rv-var").unwrap();
        let id = format!("{holder}@L15-16");
        dotted(doc, &id,
            "self holds a mutable reference here. While self.tasks is mutably borrowed, you can’t use self.tasks through self or borrow the whole target.",
            "self holds a mutable reference. Mutable borrow of self.tasks. No use of self.tasks through self or borrow of the whole target.", true);
        let y = bar.attribute("y1").unwrap();
        for side in ["side1", "side2"] {
            let key = format!("{id}:branch_line:revoked_privilege#2/{side}");
            let hit = at(doc, &key).first_element_child().unwrap();
            assert!(hit.attribute("d").unwrap().ends_with(&format!(" {y}")));
        }
    });
}
