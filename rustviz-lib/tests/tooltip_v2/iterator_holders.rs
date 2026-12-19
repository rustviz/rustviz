//! A live binding, a live loan and the value a reference points to are
//! distinct. Check both styles on the actual mark and compile the edits
//! that distinguish the cases. No example has to run.
use super::{render_source, replay};
use roxmltree::Document;
use std::{fs, process::Command};

fn probe(source: &str, expected: Option<&str>) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("probe.rs"), source).unwrap();
    let run = Command::new("rustc")
        .current_dir(dir.path())
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "-Awarnings",
            "--emit=metadata",
            "probe.rs",
        ])
        .output()
        .unwrap();
    let errors = String::from_utf8(run.stderr).unwrap();
    match expected {
        None => assert!(run.status.success(), "{source}\n{errors}"),
        Some(code) => assert!(
            !run.status.success() && errors.contains(&format!("error[{code}]")),
            "{source}\nexpected {code}\n{errors}"
        ),
    }
}

fn draw(name: &str, source: &str) -> String {
    let d = tempfile::tempdir().unwrap();
    render_source(d.path(), name, source, false).0
}

// Check each matching line or dot separately. A true statement on a
// neighbouring mark doesn't repair a misleading one on this stroke.
fn both(svg: &str, prefix: &str, at: &str, check: impl Fn(&str) -> bool) {
    let doc = Document::parse(svg).unwrap();
    let mut found = false;
    for n in doc.descendants() {
        let Some(mark) = n.attribute("data-rv-id") else {
            continue;
        };
        if !mark.starts_with(prefix) || !mark.contains(at) {
            continue;
        }
        found = true;
        for attribute in [replay::TEXT, replay::BRIEF] {
            let text = n
                .attribute(attribute)
                .unwrap_or_else(|| panic!("{mark} missing {attribute}"));
            assert!(check(text), "{mark} {attribute} {text}");
        }
    }
    assert!(found, "no {prefix} mark with {at}");
}

const STALE: &str = r#"fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    let x = it.next();
    v.push(4);
}
"#;

#[test]
fn iterator_after_conflicting_call() {
    // bw0, issued for v in iter_mut, is invalidated by the push receiver.
    // The it line spans both sides of push. Only a later use conflicts.
    probe(&STALE.replace("v.push(4);", "drop(it); v.push(4);"), None);
    probe(
        &STALE.replace("v.push(4);", "v.push(4); drop(it);"),
        Some("E0499"),
    );
    let svg = draw("stale", STALE);
    both(&svg, "it@", "L3-5:line:", |s| {
        s.contains("owns its IterMut")
            && s.contains("can’t use it after push on L4")
            && s.contains("v mutably borrowed")
    });
    both(&svg, "it@", "L2-3:line:", |s| !s.contains("can’t use it"));
}

#[test]
fn option_item_after_conflicting_call() {
    // Even a discriminant query keeps the borrow live. No assumption
    // about which variant was returned by next is justified here.
    for usage in ["let _ = x.is_some();", "drop(x);"] {
        probe(
            &STALE.replace("v.push(4);", &format!("{usage} v.push(4);")),
            None,
        );
        probe(
            &STALE.replace("v.push(4);", &format!("v.push(4); {usage}")),
            Some("E0499"),
        );
    }
    let svg = draw("stale", STALE);
    both(&svg, "x@", "L3-5:line:", |s| {
        s.contains("can’t use x after push on L4")
            && s.contains("v mutably borrowed")
            && !s.contains("x holds a mutable reference")
    });
}

#[test]
fn conflict_through_a_reference() {
    // #1152. push reborrows *r. Neither the iterator nor its result
    // can extend the previous mutable reborrow of the same place.
    let src = include_str!("../../../rustviz-plugin/tests/known_bugs/1152_iter_mut_through_ref.rs");
    for name in ["it", "_x"] {
        probe(
            &src.replace("r.push(4);", &format!("r.push(4); drop({name});")),
            Some("E0499"),
        );
    }
    let svg = draw("through_ref", src);
    for name in ["it", "_x"] {
        both(&svg, &format!("{name}@"), "L7-9:line:", |s| {
            s.contains(&format!("can’t use {name} after push on L8"))
                && s.contains("*r mutably borrowed")
        });
    }
}

const TWO_LOOPS: &str = r#"fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    while let Some(x) = it.next() { *x += 1; }
    let mut it2 = v.iter_mut();
    while let Some(y) = it2.next() { *y += 1; }
    drop(v);
}
"#;

fn second_loop(text: &str) -> bool {
    text.contains("it2.next() returns Some after it.next() returned None")
        && !text.contains("matching None then Some")
}

fn both_finished(text: &str) -> bool {
    text.contains("it.next() and then it2.next() return None")
        && !text.contains("both tests match None")
}

#[test]
fn two_next_calls_have_distinct_receivers() {
    // In the reduction bb4 -> bb5 tests _8. bb13 -> bb14 tests _21,
    // a separate next call. The second borrow alone blocks the middle push.
    probe(
        &TWO_LOOPS.replace("let mut it2", "v.push(0); let mut it2"),
        None,
    );
    probe(
        &TWO_LOOPS.replace("*y += 1", "v.push(0); *y += 1"),
        Some("E0499"),
    );
    probe(&TWO_LOOPS.replace("drop(v);", "v.push(0); drop(v);"), None);
    let svg = draw("loops", TWO_LOOPS);
    both(&svg, "next>y@", "L5:arrow:", second_loop);
    both(&svg, "y@", "L5:dot:", second_loop);
    both(&svg, "v@", "L6:dot:", |s| {
        both_finished(s) && s.contains("drop")
    });
    both(&svg, "v>drop@", "L6:arrow:", both_finished);
    both(&svg, "next>x@", "L3:arrow:", |s| !s.contains("it2"));
}

#[test]
fn reused_item_name_does_not_join_two_loops() {
    let src = include_str!("../../../rustviz-plugin/tests/same_name_bindings_1400.rs");
    let svg = draw("same_name", src);
    both(&svg, "next>e@", "L82:arrow:", second_loop);
    both(&svg, "v@", "L85:dot:", both_finished);
    both(&svg, "v@", "L85:call:", both_finished);
    // Both e names are local to their loops. The first call cannot
    // already be selecting the second loop’s item.
    both(&svg, "next>e@", "L78:arrow:", |s| !s.contains("it2"));
}

#[test]
fn changing_a_field_does_not_replace_the_borrow_checkers_holder() {
    let src = r#"struct Cursor<'a> { slice: &'a str }
fn f(mut first: String, second: String) {
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
"#;
    let field = "cur.slice = &second;";
    probe(
        &src.replace(field, "cur.slice = &second; first.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(field, "cur = Cursor { slice: &second }; first.push('?');"),
        None,
    );
    let svg = draw("cursor", src);
    both(&svg, "first@", "L6-8:line:", |s| {
        s.contains("cur.slice")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
}

#[test]
fn borrowed_for_next_pass_even_after_field_overwrite() {
    let src = r#"// Two lenders and a projected write.
struct Cursor<'a> {
    slice: &'a str,
}

fn main() {
    let mut first = String::from("one");
    let second = String::from("two");
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
"#;
    // The field assignment keeps the old loan tracked, even though
    // rustc has stored a pointer derived from second into cur.slice.
    let field = "cur.slice = &second;";
    probe(
        &src.replace(field, "cur.slice = &second; first.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(field, "cur = Cursor { slice: &second }; first.push('?');"),
        None,
    );
    let svg = draw("across_iterations", src);
    both(&svg, "first@", "L12-14:line:", |s| {
        s.contains("cur.slice")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
    both(&svg, "first@", "L10-12:line:", |s| {
        !s.contains("through cur")
    });
}

#[test]
fn shared_lifetime_is_not_result_identity() {
    let src = r#"// The two bodies return the same input, but only the first signature ties both.
fn always_first_tied<'a>(a: &'a str, _b: &'a str) -> &'a str {
    a
}

fn always_first_free<'a, 'b>(a: &'a str, _b: &'b str) -> &'a str {
    a
}

fn main() {
    let a = String::from("left");
    let mut b = String::from("right");
    let r1 = always_first_free(&a, &b);
    b.push('!');
    let _ = r1.len();
    let r2 = always_first_tied(&a, &b);
    let _ = r2.len();
    b.push('?');
}
"#;
    for (anchor, expected) in [("b.push('!');", None), ("let _ = r2.len();", Some("E0502"))] {
        probe(
            &src.replace(anchor, &format!("let _ = &mut b; {anchor}")),
            expected,
        );
    }
    let svg = draw("tied_result", src);
    both(&svg, "b@", "L16-17:line:", |s| {
        s.contains("b immutably borrowed") && s.contains("r2") && !s.contains("through r2")
    });
    assert!(svg.contains("signature keeps b immutably borrowed"));
    both(&svg, "b@", "L13-14:line:", |s| !s.contains("borrowed"));
}

#[test]
fn first_call_blocks_both_values() {
    let calls = "v.push(4);\n    v.push(5);\n    v.clear();";
    let src = STALE.replace("v.push(4);", calls);
    for name in ["it", "x"] {
        let use_it = format!("drop({name});");
        probe(&src.replace(calls, &format!("{use_it} {calls}")), None);
        probe(
            &src.replace("v.push(5);", &format!("{use_it} v.push(5);")),
            Some("E0499"),
        );
    }
    let svg = draw("first_call", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-7:line:", |s| {
            s.contains("after push on L4") && !s.contains("clear")
        });
    }
}

#[test]
fn second_iterator_uses_the_written_method() {
    let src = STALE.replace("v.push(4);", "let again = v.iter_mut();\n    drop(again);");
    let svg = draw("two_borrows", &src);
    for name in ["it", "x"] {
        probe(
            &src.replace("drop(again);", &format!("drop(again); drop({name});")),
            Some("E0499"),
        );
        both(&svg, &format!("{name}@"), "L3-6:line:", |s| {
            s.contains("after iter_mut on L4") && !s.contains("deref")
        });
    }
}

#[test]
fn shared_iterator_and_copied_item_have_different_limits() {
    let src = STALE.replace("iter_mut()", "iter()");
    probe(
        &src.replace("v.push(4);", "v.push(4); let _ = x.is_some();"),
        Some("E0502"),
    );
    let svg = draw("shared", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains("after push on L4") && s.contains("v immutably borrowed")
        });
    }
    // The adapter still borrows the vector. Its item is now i32.
    let copied = src
        .replace("v.iter()", "v.iter().copied()")
        .replace("v.push(4);", "v.push(4);\n    drop(x);");
    probe(&copied, None);
    probe(&copied.replace("drop(x);", "drop(it);"), Some("E0502"));
    let svg = draw("copied_item", &copied);
    both(&svg, "it@", "L3-6:line:", |s| {
        s.contains("after push on L4")
    });
    both(&svg, "x@", "L3-5:line:", |s| !s.contains("can’t use"));
}

#[test]
fn a_read_can_conflict_but_an_unrelated_write_cannot() {
    let src = STALE.replace("v.push(4);", "let _ = v.len();");
    probe(
        &src.replace("v.len();", "v.len(); drop(it);"),
        Some("E0502"),
    );
    let svg = draw("read_conflict", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains("after len on L4") && s.contains("v mutably borrowed")
        });
    }
    let disjoint = STALE
        .replace("mut v:", "mut other: Vec<i32>, mut v:")
        .replace("v.push(4);", "other.push(4);\n    drop(x);\n    drop(it);");
    probe(&disjoint, None);
    let svg = draw("disjoint", &disjoint);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-", |s| {
            !s.contains("can’t use")
        });
    }
}

#[test]
fn replacing_or_moving_the_lender_closes_the_window() {
    for (op, why, error) in [
        ("v = vec![];", "the assignment", "E0506"),
        ("drop(v);", "the move", "E0505"),
    ] {
        let src = STALE.replace("v.push(4);", op);
        let svg = draw("change_lender", &src);
        for name in ["it", "x"] {
            probe(&src.replace(op, &format!("drop({name}); {op}")), None);
            probe(
                &src.replace(op, &format!("{op} drop({name});")),
                Some(error),
            );
            let line = if op == "drop(v);" && name == "x" {
                "L4-5:line:"
            } else {
                "L3-5:line:"
            };
            both(&svg, &format!("{name}@"), line, |s| {
                s.contains(&format!("after {why} on L4")) && s.contains("v mutably borrowed")
            });
        }
    }
}

#[test]
fn conditional_item_use_can_end_before_a_conflict() {
    let src = STALE.replace(
        "v.push(4);",
        "if let Some(item) = x {\n        *item += 1;\n    }\n    v.push(4);",
    );
    probe(&src.replace("v.push(4);", "drop(it); v.push(4);"), None);
    probe(
        &src.replace("v.push(4);", "v.push(4); drop(it);"),
        Some("E0499"),
    );
    let svg = draw("join_before_push", &src);
    both(&svg, "it@", "L6-8:line:", |s| {
        s.contains("after push on L7")
    });
    both(&svg, "it@", "L4-6:line:", |s| !s.contains("can’t use"));
}

#[test]
fn same_loan_limit_on_a_later_stroke() {
    let src = TWO_LOOPS
        .replace("drop(v);", "v.push(4);\n    drop(v);")
        .replace("it2", "other");
    // Using the first iterator even before push conflicts with the
    // second iter_mut, while the second iterator is still usable.
    probe(&src.replace("v.push", "drop(it); v.push"), Some("E0499"));
    probe(&src.replace("v.push", "drop(other); v.push"), None);
    probe(
        &src.replace("drop(v);", "drop(other); drop(v);"),
        Some("E0499"),
    );
    let svg = draw("two_loans", &src);
    both(&svg, "it@", "L5-8:line:", |s| {
        s.contains("after iter_mut on L4")
    });
    both(&svg, "other@", "L5-8:line:", |s| {
        s.contains("after push on L6")
    });
    both(&svg, "next>y@", "L5:arrow:", |s| {
        s.contains("other.next() returns Some after it.next() returned None")
    });

    // An unrelated inherent method with the same spelling and return
    // type is not the lang item, even if it also borrows its receiver.
    let inherent = r#"struct Counter;
impl Counter {
    fn next(&mut self) -> Option<u8> { None }
}
fn f(mut it: Counter, mut it2: Counter) {
    while let Some(x) = it.next() { drop(x); }
    while let Some(y) = it2.next() { drop(y); }
    drop(it2);
}
"#;
    let svg = draw("inherent", &inherent);
    both(&svg, "next>y@", "L7:arrow:", |s| !s.contains("it2.next()"));
}

#[test]
fn signature_ties_also_apply_after_a_conversion() {
    // The argument of longest is an unnamed as_str result. The other
    // argument is already a reference. Their formal lifetimes match.
    let src = include_str!("../../../rustviz-plugin/tests/book/c10_06_longest.rs");
    probe(
        &src.replace("println!", "drop(string1); println!"),
        Some("E0505"),
    );
    let line = src.lines().find(|l| l.contains("println!")).unwrap();
    probe(&src.replace(line, "    drop(string1);"), None);
    let svg = draw("converted_signature", src);
    both(&svg, "string1@", "L8-9:line:", |s| {
        s.contains("string1 immutably borrowed")
            && s.contains("result")
            && !s.contains("through result")
    });
}

const BREAK: &str = r#"pub fn f(v: Vec<String>, s: String) {
    for t in v {
        if t.is_empty() {
            drop(s);
            break;
        }
        drop(t);
    }
    let n = 1;
}
"#;

fn check_loop_exits(svg: &str) {
    both(svg, "(temporary)@", "L5:dot:exit_path_drop", |s| {
        s.contains("if t.is_empty()") && s.contains("iterator") && s.contains("drop")
    });
    both(svg, "(temporary)@", "L8:dot:temporary_drop", |s| {
        s.contains("iterator")
            && s.contains("early exit")
            && s.contains("next()")
            && s.contains("None")
            && (s.contains("once") || s.contains("One iterator drop"))
    });
}

#[test]
fn breaking_and_running_out_of_items_share_one_iterator_drop() {
    // NLL bb4 -> bb6 -> bb8 and the path from bb11 via the item
    // destructor both lead to bb18[3], drop(_6). The item is separate.
    for anchor in ["break;", "let n = 1;"] {
        probe(
            &BREAK.replace(anchor, &format!("let _ = &v; {anchor}")),
            Some("E0382"),
        );
    }
    let svg = draw("forbreak", BREAK);
    check_loop_exits(&svg);
    both(&svg, "(temporary)>t@", "L2:arrow:", |s| {
        s.contains("iterator item") && s.contains("to t")
    });
    both(&svg, "v>(temporary)@", "L2:arrow:", |s| {
        s.contains("from v to the for loop")
    });
    // With no other exit, don't invent an alternative.
    let straight = BREAK.replace(
        "        if t.is_empty() {\n            drop(s);\n            break;\n        }\n",
        "",
    );
    let svg = draw("straight", &straight);
    both(&svg, "(temporary)@", ":dot:temporary_drop", |s| {
        !s.contains("early exit")
    });
}

#[test]
fn a_drain_keeps_the_vector_borrowed_until_the_same_exit() {
    let src = BREAK
        .replace("f(v:", "f(mut v:")
        .replace("in v {", "in v.drain(..) {")
        .replace("let n = 1;", "v.clear();");
    probe(&src, None);
    probe(&src.replace("break;", "v.clear(); break;"), Some("E0499"));
    let svg = draw("drain_exit", &src);
    check_loop_exits(&svg);
    both(&svg, "t@", "L2:dot:acquire", |s| {
        s.contains("moved from the iterator’s next item")
    });
}

#[test]
fn replacing_a_holder_restores_use_of_its_new_value() {
    let src = r#"fn f(mut data: Vec<i32>, more: Vec<i32>) {
    let mut it = data.iter();
    let mut x = it.next();
    data.push(4);
    it = more.iter();
    x = it.next();
    drop(x);
    drop(it);
}
"#;
    probe(src, None);
    for action in ["drop(it);", "let _ = x.is_some();"] {
        probe(
            &src.replace("data.push(4);", &format!("data.push(4); {action}")),
            Some("E0502"),
        );
    }
    let svg = draw("reassigned", src);
    both(&svg, "it@", "L3-5:line:", |s| {
        s.contains("this value of it after push on L4")
    });
    both(&svg, "x@", "L3-6:line:", |s| {
        s.contains("this value of x after push on L4")
    });
    both(&svg, "it@", "L6-8:line:", |s| !s.contains("can’t use"));
    both(&svg, "x@", "L6-7:line:", |s| !s.contains("can’t use"));
}

#[test]
fn tuple_field_write_and_whole_replacement_differ() {
    let src = r#"fn f(mut first: String, second: String) {
    let mut cur = (&first, 0);
    cur.0 = &second;
    let _ = cur.0.len();
    first.push('!');
}
"#;
    let replace = src.replace("cur.0 = &second;", "cur = (&second, 0);");
    let check = |s: &str| {
        s.replace(
            "let _ = cur.0.len();",
            "first.push('?'); let _ = cur.0.len();",
        )
    };
    probe(&check(src), Some("E0502"));
    probe(&check(&replace), None);
    let svg = draw("tuple_field", src);
    both(&svg, "first@", "L3-4:line:", |s| {
        s.contains("cur.0")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
    let svg = draw("whole_tuple", &replace);
    both(&svg, "first@", "L2-5:line:full_privilege", |s| {
        s.contains("owns its String") && !s.contains("borrowed")
    });
}

#[test]
fn projected_holder_stays_unnamed_until_the_end_of_its_let() {
    let src = r#"struct Holder<'a> { field: &'a String }
fn f(mut left: String, right: String) {
    let mut holder = Holder {
        field: &left
    };
    holder.field = &right;
    let n = holder.field.len();
    left.push('!');
}
"#;
    let edit = "holder.field = &right;";
    probe(
        &src.replace(edit, "holder.field = &right; left.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(edit, "holder = Holder { field: &right }; left.push('?');"),
        None,
    );
    let svg = draw("let_holder", src);
    // On L4 the old loan exists but the binding isn't ready to name.
    both(&svg, "left@", "L4-5:line:", |s| {
        s.contains("left")
            && s.contains("borrow")
            && !s.contains("holder")
            && !s.contains("of .")
            && !s.trim_start().starts_with("keep ")
    });
    both(&svg, "left@", "L6-7:line:", |s| {
        s.contains("holder.field") && s.contains("left immutably borrowed")
    });
}

#[test]
fn multiline_call_names_only_the_completed_result() {
    let src = r#"fn choose<'a>(x: &'a str, _y: &'a str) -> &'a str { x }

fn f(left: String, right: String) {
    let answer = choose(
        &left,
        &right
    );
    let n = answer.len();
}
"#;
    let use_answer = "let n = answer.len();";
    probe(
        &src.replace(use_answer, "drop(right); let n = answer.len();"),
        Some("E0505"),
    );
    probe(
        &src.replace(use_answer, "let n = answer.len(); drop(right);"),
        None,
    );
    let svg = draw("let_result", src);
    both(&svg, "right@", "L6-7:line:", |s| {
        s.contains("right")
            && s.contains("borrow")
            && !s.contains("answer")
            && !s.contains("for .")
            && !s.trim_start().starts_with("keep ")
    });
    both(&svg, "right@", "L7-8:line:", |s| {
        s.contains("right immutably borrowed") && s.contains("answer") && !s.contains("through")
    });
}

#[test]
fn a_mutable_result_can_also_keep_two_lenders_borrowed() {
    let src = r#"fn choose<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a mut i32 { x }
fn f(mut left: i32, mut right: i32) {
    let answer = choose(&mut left, &mut right);
    *answer += 1;
    drop(answer);
    right += 1;
}
"#;
    // The returned reference points to left. The signature also keeps
    // the loan of right live until the result's last direct use.
    probe(src, None);
    probe(
        &src.replace("drop(answer);", "right += 1; drop(answer);"),
        Some("E0503"),
    );
    probe(
        &src.replace("_y: &'a mut", "_y: &mut")
            .replace("drop(answer);", "right += 1; drop(answer);"),
        None,
    );
    let svg = draw("tied_mutable", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains(&format!("{name} mutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
                && s.contains("direct")
        });
    }
}

#[test]
fn conditional_item_drop_does_not_hide_the_iterator_exit_test() {
    // Reduced from exit_maybe_moved_1194. The outer test in bb9
    // selects the break. Both outcomes of bb10 reach bb14, where
    // the possibly moved k is distinct from the iterator in bb21.
    let src = r#"fn at_break(v: Vec<i32>) {
    for x in v {
        let k = String::from("a");
        if x > 1 {
            if x > 2 {
                drop(k);
            }
            break;
        }
        println!("{}", k);
    }
}
"#;
    probe(src, None);
    for var in ["v", "k"] {
        probe(
            &src.replace("break;", &format!("let _ = &{var}; break;")),
            Some("E0382"),
        );
    }
    for (outer, inner) in [("x > 1", "x > 2"), ("x < 1", "x < 0")] {
        let code = src.replace("x > 1", outer).replace("x > 2", inner);
        let svg = draw("guarded_break", &code);
        // The SVG markup still holds the viewer's escaped text.
        let (outer, inner) = (replay::escape(outer), replay::escape(inner));
        both(&svg, "(temporary)@", "L8:dot:exit_path_drop", |s| {
            s.contains(&outer)
                && !s.contains(&inner)
                && s.contains("iterator")
                && s.contains("drop")
        });
        both(&svg, "(temporary)@", "L11:dot:temporary_drop", |s| {
            s.contains("early exit") && s.contains("None") && !s.contains(&outer)
        });
    }
    let svg = draw("no_break", &src.replace("break;", "continue;"));
    both(&svg, "(temporary)@", "L11:dot:temporary_drop", |s| {
        !s.contains("early exit") && !s.contains(&replay::escape("x >"))
    });
}

#[test]
fn replacing_a_reference_through_an_iterator_item_preserves_the_loan() {
    // #1395. The Vec contains just one element. Writing through slot
    // changes that element to &second. A use of refs still keeps the
    // original borrow of first live across this assignment.
    let code = r#"fn replace(mut first: String, second: String) {
    let mut refs = vec![&first];
    let slot = refs.iter_mut().next().unwrap();
    *slot = &second;
    println!("{:?}", refs);
    first.push('!');
}
"#;
    for source in [
        code.to_owned(),
        code.replace("vec![&first]", "vec![(&first, 0)]")
            .replace("*slot =", "slot.0 ="),
    ] {
        probe(&source, None);
        let before = source.replace("    println!", "    first.push('!');\n    println!");
        probe(&before, Some("E0502"));
        let svg = draw("write_through_item", &source);
        both(&svg, "first@", "L2-5:line:partial_privilege", |s| {
            s.contains("first")
                && s.contains("refs")
                && s.contains("borrowed")
                && !s.contains("through refs")
        });
    }
    // Replacing the whole container kills the previous loan instead.
    let replaced = code
        .replace("*slot = &second;", "refs = vec![&second];")
        .replace("    println!", "    first.push('!');\n    println!");
    probe(&replaced, None);
}

#[test]
fn replacing_an_aggregate_field_can_leave_its_old_loan_live() {
    // #655. A field with its own lifetime is replaced as a unit.
    // Using the outer struct, even its integer field alone, keeps the
    // original lender borrowed. Reassigning the entire holder ends it.
    let src = r#"struct Part<'a> { r: &'a String }
struct Holder<'a> { inner: Part<'a>, n: i32 }
fn run(mut source: String, other: String) {
    let mut holder = Holder { inner: Part { r: &source }, n: 1 };
    let new_part = Part { r: &other };
    holder.inner = new_part;
    println!("{} {}", holder.inner.r, holder.n);
    source.push('!');
}
"#;
    probe(src, None);
    let early = src.replace("    println!", "    source.push('!');\n    println!");
    probe(&early, Some("E0502"));
    probe(
        &early.replace(
            "holder.inner = new_part;",
            "holder = Holder { inner: new_part, n: 1 };",
        ),
        None,
    );
    probe(
        &src.replace("source.push('!');", "source.push('!'); drop(holder.n);"),
        Some("E0502"),
    );
    let svg = draw("replace_part", src);
    both(&svg, "source@", "L4-7:line:partial_privilege", |s| {
        s.contains("holder.inner")
            && s.contains("source")
            && s.contains("borrowed")
            && !s.contains("through holder")
    });
    let call = src.replace(
        "    let new_part = Part { r: &other };",
        "    fn new_part(s: &String) -> Part<'_> { Part { r: s } }",
    );
    let call = call.replace("= new_part;", "= new_part(&other);");
    probe(&call, None);
    probe(
        &call.replace("    println!", "    source.push('!');\n    println!"),
        Some("E0502"),
    );
    let svg = draw("replace_with_call", &call);
    both(&svg, "source@", "L4-7:line:partial_privilege", |s| {
        s.contains("holder") && s.contains("source") && !s.contains("through holder")
    });
}

#[test]
fn return_ties_need_not_be_the_only_two_arguments() {
    // Use the formal lifetime on arguments 1 and 3. The intervening
    // bool has no bearing on the lifetime of answer.
    let src = r#"fn first<'a>(x: &'a String, _flag: bool, _y: &'a String) -> &'a String { x }
fn run(left: String, mut right: String) {
    let answer = first(&left, false, &right);
    println!("{}", answer);
    right.push('!');
}
"#;
    let early = |s: &str| s.replace("    println!", "    right.push('!');\n    println!");
    probe(src, None);
    probe(&early(src), Some("E0502"));
    let free = src.replace("_y: &'a String", "_y: &String");
    probe(&early(&free), None);
    let svg = draw("three_arguments", src);
    for input in ["left", "right"] {
        both(&svg, &format!("{input}@"), "L3-4:line:", |s| {
            s.contains(&format!("{input} immutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
    let svg = draw("one_tie", &free);
    assert!(!svg.contains("right immutably borrowed for answer"));
    assert!(!svg.contains("answer keeps right"));
    let more = src
        .replace("_flag: bool", "_other: &'a String")
        .replace("run(left:", "run(other: String, left:")
        .replace("false,", "&other,");
    probe(&more, None);
    probe(&early(&more), Some("E0502"));
    let svg = draw("three_ties", &more);
    for input in ["left", "other", "right"] {
        both(&svg, &format!("{input}@"), "L3-4:line:", |s| {
            s.contains(&format!("{input} immutably borrowed")) && s.contains("answer")
        });
    }
}

#[test]
fn an_unrelated_parameter_can_separate_two_mutable_ties() {
    // If the signature returns a shared reference, retain the
    // distinction between its permission and the inputs' loans.
    let shared = r#"fn first<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, &mut right);
    println!("{}", answer);
    right += 1;
}
"#;
    for code in [
        shared.to_owned(),
        shared
            .replace("_y:", "_flag: bool, _y:")
            .replace(", &mut right", ", true, &mut right"),
    ] {
        probe(&code, None);
        probe(
            &code.replace("println!", "right += 1; println!"),
            Some("E0503"),
        );
        let svg = draw("shared_result", &code);
        both(&svg, "right@", "L3-4:line:", |s| {
            s.contains("immutable reference answer")
                && s.contains("right")
                && (s.contains("mutable borrow of right") || s.contains("right mutably borrowed"))
                && s.contains("direct")
        });
    }
    let src = r#"fn first<'a>(x: &'a mut i32, _flag: bool, _y: &'a mut i32) -> &'a mut i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, false, &mut right);
    *answer += 1;
    right += 1;
}
"#;
    probe(src, None);
    probe(
        &src.replace("*answer +=", "right += 1; *answer +="),
        Some("E0503"),
    );
    let svg = draw("mutable_ties", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-4:line:", |s| {
            s.contains(&format!("{name} mutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
                && s.contains("direct")
        });
    }
}

#[test]
fn an_absent_result_can_keep_an_input_borrowed() {
    // answer contains no reference at all. The type still makes a
    // subsequent use of answer depend on the loan of right.
    let src = r#"fn none<'a>(_x: &'a String, _y: &'a String) -> Option<&'a String> { None }
fn run(left: String, mut right: String) {
    let answer = none(&left, &right);
    println!("{:?}", answer);
    right.push('!');
}
"#;
    let early = src.replace("    println!", "    right.push('!');\n    println!");
    probe(src, None);
    probe(&early, Some("E0502"));
    probe(&early.replace("Option<&'a", "Option<&'static"), None);
    let svg = draw("always_none", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-4:line:", |s| {
            s.contains(&format!("{name} immutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
    let svg = draw(
        "unrelated_lifetime",
        &src.replace("Option<&'a", "Option<&'static"),
    );
    assert!(!svg.contains("right immutably borrowed for"));
    assert!(!svg.contains("answer keeps right"));
}

#[test]
fn a_returned_enum_can_use_its_empty_or_error_variant() {
    let src = r#"fn failure<'a>(_x: &'a String) -> Result<&'a String, i32> { Err(1) }
fn run(mut right: String) {
    let answer = failure(&right);
    println!("{:?}", answer);
    right.push('!');
}
"#;
    let custom = format!(
        "#[derive(Debug)] enum Response<'a> {{ Empty, Found(&'a String) }}\n{}",
        src.replace("Result<&'a String, i32>", "Response<'a>")
            .replace("Err(1)", "Response::Empty")
    );
    for (code, line) in [(src, "L3-4:line:"), (custom.as_str(), "L4-5:line:")] {
        probe(code, None);
        let early = code.replace("    println!", "    right.push('!');\n    println!");
        probe(&early, Some("E0502"));
        let svg = draw("other_variant", code);
        both(&svg, "right@", line, |s| {
            s.contains("right immutably borrowed")
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
}

#[test]
fn matching_an_option_keeps_the_borrow_even_for_a_missing_index() {
    let src = include_str!("../../../rustviz-plugin/tests/book/c8_03_vec_get_match.rs");
    for code in [src.to_owned(), src.replace("get(2)", "get(99)")] {
        let code = code.replace("let v =", "let mut v =");
        probe(&code, None);
        probe(
            &code.replace("match third", "let _ = v.len(); match third"),
            None,
        );
        probe(
            &code.replace("match third", "v.push(6); match third"),
            Some("E0502"),
        );
        probe(
            &code.replace("match third", "drop(v); match third"),
            Some("E0505"),
        );
        let svg = draw("item_or_none", &code);
        both(&svg, "v@", "L3-4:line:", |s| {
            s.contains("third")
                && s.contains("v immutably borrowed")
                && !s.contains("through third")
        });
    }
}

// The loop header also has the initial loan. At the end of the body,
// borrowck has only the loan from the assignment on this predecessor.
const LOOP_LOAN: &str = r#"pub fn f(mut a: String, mut b: String, v: Vec<bool>) {
    let mut r = &mut a;
    for swap in v {
        r.push('?');
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
    }
    r.clear();
}
"#;

fn check_renewal(source: &str, change: &str) {
    let before = source.replace(change, &format!("        a.clear();\n{change}"));
    let after = source.replace(change, &format!("{change}\n        a.clear();"));
    probe(&before, None);
    probe(&after, Some("E0499"));
}

#[test]
fn loop_back_edge_after_reference_reassignment() {
    check_renewal(LOOP_LOAN, "        r = &mut a;");
    let svg = draw("lateref", LOOP_LOAN);
    both(&svg, "a@", "L9-10:line:", |s| {
        s.contains("L9’s mutable borrow of a")
            && !s.contains("L2")
            && s.contains("can’t use it directly")
    });
    both(&svg, "a@", "L2-3:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });

    // Without this replacement the original loan really can reach the
    // loop head along the same edge. The use itself is not its issuer.
    let retained = LOOP_LOAN.replace("        r = &mut a;", "        r.push('!');");
    let svg = draw("retained", &retained);
    both(&svg, "a@", "L8-10:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });
}

#[test]
fn loop_back_edge_after_parameter_reborrow() {
    let source = r#"pub fn f(a: &mut String, b: &mut String, v: Vec<bool>) {
    let mut r = &mut *a;
    for flag in v {
        r.clear();
        if flag {
            r = &mut *b;
            continue;
        }
        r = &mut *a;
    }
    r.clear();
    a.clear();
    b.clear();
}
"#;
    check_renewal(source, "        r = &mut *a;");
    let svg = draw("rswitch", source);
    both(&svg, "a@", "L9-10:line:", |s| {
        s.contains("L9")
            && !s.contains("L2")
            && s.contains("reborrow")
            && s.contains("can’t access *a through a")
    });
    both(&svg, "a@", "L2-3:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });
}

#[test]
fn loop_back_edge_with_initial_reference_moved_from_a_temporary() {
    let source = r#"pub fn f(mut a: String, mut b: String, picks: Vec<bool>) {
    let mut current;
    current = &mut a;
    for pick in picks {
        current.clear();
        if pick {
            current = &mut b;
            continue;
        }
        current = &mut a;
    }
    current.push('!');
}
"#;
    check_renewal(source, "        current = &mut a;");
    let svg = draw("separate", source);
    both(&svg, "a@", "L10-11:line:", |s| {
        s.contains("L10’s mutable borrow of a")
            && !s.contains("L3")
            && s.contains("can’t use it directly")
    });
    both(&svg, "a@", "L3-4:line:", |s| {
        s.contains("L3") && !s.contains("L10")
    });
}

#[test]
fn loop_back_edge_after_a_use_of_the_new_reference() {
    let code = LOOP_LOAN.replace(
        "        r = &mut a;",
        "        r = &mut a;\n        r.push('!');",
    );
    check_renewal(&code, "        r = &mut a;");
    let svg = draw("later", &code);
    both(&svg, "a@", "L9-11:line:", |s| {
        s.contains("L9’s mutable borrow of a")
            && !s.contains("L2")
            && s.contains("can’t use it directly")
    });
}
