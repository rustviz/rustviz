//! MIR puts several outcomes on the same source brace. Keep the
//! choice of edge visible on both styles of the actual pointer target.
use super::*;

pub(super) fn inspect(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    check(&doc);
}

pub(super) fn at<'a, 's>(doc: &'a Document<'s>, mark: &str) -> roxmltree::Node<'a, 's> {
    let mut targets = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(mark));
    let node = targets.next().unwrap_or_else(|| panic!("missing {mark}"));
    assert!(targets.next().is_none(), "ambiguous {mark}");
    node
}

#[test]
fn sibling_call_returns_before_the_join() {
    // Nested labelled break, ordinary match result and this call all
    // reach the same block. &s in the tail after String::new() succeeds.
    // &s after the let fails E0382. Check the bevel-adjacent segment too.
    inspect("nested", NESTED, |doc| {
        for suffix in ["", "#2", "/side1", "/side2", "#2/side1", "#2/side2"] {
            let mark = format!("s@L12-13:branch_line:full_privilege{suffix}");
            let stroke = at(doc, &mark);
            assert_eq!(stroke.attribute("data-rv-leg"), Some("9.1"));
            assert_eq!(stroke.attribute("data-rv-state"), Some("full_privilege"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = stroke.attribute(attr).unwrap();
                assert!(
                    words.starts_with("In the else branch, s still owns its String"),
                    "{words}"
                );
                assert!(!words.contains("moved"), "{words}");
            }
        }
        let common = at(doc, "s@L13-15:line:full_privilege_uninit");
        assert!(common
            .attribute(replay::TEXT)
            .unwrap()
            .contains("s may have been moved"));
        assert!(common
            .attribute(replay::BRIEF)
            .unwrap()
            .contains("s may have moved"));
    });
}

fn check_exits(doc: &Document<'_>, binding: &str, moved: usize, brace: usize, exit: Option<&str>) {
    let dot = at(
        doc,
        &format!("{binding}@L{brace}:dot:owner_go_out_of_scope"),
    );
    // The failing test drops the value on a line of its own.
    let rejected = at(
        doc,
        &format!("{binding}@L{brace}:dot:owner_go_out_of_scope#2"),
    );
    let transfer = at(doc, &format!("{binding}@L{moved}:dot:move"));
    for (attr, consequence, after) in [
        (
            replay::TEXT,
            "Its resource is dropped.",
            "goes out of scope.",
        ),
        (replay::BRIEF, "Resource dropped.", "leaves scope."),
    ] {
        let failed = format!("If the condition fails after binding {binding}, {binding} goes out of scope. {consequence}");
        let success = format!("After the move on L{moved}, {binding} {after}");
        assert_eq!(rejected.attribute(attr).unwrap(), failed);
        // A `break` after the move has its own clause behind it.
        let expected = match exit {
            Some(heading) => format!("{success} {heading}{binding} {after}"),
            None => success,
        };
        assert_eq!(dot.attribute(attr).unwrap(), expected);
        let moved_words = transfer.attribute(attr).unwrap();
        assert!(
            moved_words.starts_with("When ") && moved_words.contains(binding),
            "{moved_words}"
        );
    }
}

#[test]
fn condition_failed_before_drop_call() {
    // Some then either false edge drops _6. Once L3 has moved _6
    // into the argument, &x gives E0382 and no scope drop can run.
    inspect("dropchain", DROPCHAIN, |doc| check_exits(doc, "x", 3, 4, None));
}

#[test]
fn condition_failed_after_one_or_two_bindings() {
    // _4 reaches its destructor through three failed tests. _8
    // reaches its destructor only on the final false comparison.
    // Moving both into the tuple makes &x fail with E0382.
    inspect("chain", CHAIN, |doc| {
        check_exits(doc, "x", 6, 7, None);
        check_exits(doc, "y", 6, 7, None);
    });
}

#[test]
fn loop_condition_failed_or_body_moved() {
    // A failed guard drops _8. L3 instead moves _8 to _13 on
    // the body edge. &s after push gives E0382. Keep break distinct.
    inspect("guardwhile", GUARDWHILE, |doc| {
        check_exits(doc, "s", 3, 6, Some("On the break at L4, in the if x.len() &gt; 1 branch, "));
        let stop = at(doc, "s@L6:dot:owner_go_out_of_scope");
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = stop.attribute(attr).unwrap();
            assert!(
                words.contains(" On the break at L4, in the if x.len() &gt; 1 branch, s "),
                "{words}"
            );
            assert!(!words.contains("dropped"), "{words}");
        }
    });
}

const NESTED: &str = r#"fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            0 => 'pick: {
                if s.is_empty() { break 'pick s; }
                s.clone()
            },
            1 => return,
            _ => s,
        }
    } else {
        String::new()
    };
    drop(result);
}
"#;

const CHAIN: &str = r#"fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a
        && !x.is_empty()
        && let Some(y) = b
        && x != y {
        drop((x,y));
    } else {
        let k = 0;
    }
}
"#;

// One local, different kinds of exit on the same brace.
mod outcome_headings {
    use super::*;

    #[test]
    fn named_success_does_not_make_the_drop_unconditional() {
        // NLL bb5 tests c. bb7 tests the comparison. Either false
        // edge reaches bb12 with _8 live. The success route moves
        // _8 into _13 and the elaborated MIR has no drop there.
        inspect("straight", r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        v.push(x);
    }
    v.clear();
}
"#, |doc| {
            let dot = at(doc, "s@L5:dot:owner_go_out_of_scope");
            let failed = at(doc, "s@L5:dot:owner_go_out_of_scope#2");
            let m = at(doc, "s@L3:dot:move");
            for (style, drop, end) in [
                (
                    replay::TEXT,
                    "Its resource is dropped.",
                    "goes out of scope.",
                ),
                (replay::BRIEF, "Resource dropped.", "leaves scope."),
            ] {
                let ok = "When c is true and s.len() &gt; 0, s";
                assert_eq!(dot.attribute(style).unwrap(), format!("{ok} {end}"));
                assert_eq!(failed.attribute(style).unwrap(),
                    format!("If the condition fails after binding s, s goes out of scope. {drop}"));
                assert!(m.attribute(style).unwrap().starts_with(ok));
            }
        });
    }

    #[test]
    fn after_move_also_distinguishes_break_from_fallthrough() {
        // The same two failures reach bb18. The consuming move
        // precedes bb9, where true ends _8 at bb25 on break and
        // false ends _8 at bb22 however the nested test of c goes.
        inspect("guarded_consumption", r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        if x.len() > 1 { break; }
        if c { v.push(x); }
    }
    v.clear();
}
"#, |doc| {
            let dot = at(doc, "s@L6:dot:owner_go_out_of_scope");
            let failed = at(doc, "s@L6:dot:owner_go_out_of_scope#2");
            for (style, drop, end) in [
                (
                    replay::TEXT,
                    "Its resource is dropped.",
                    "goes out of scope",
                ),
                (replay::BRIEF, "Resource dropped.", "leaves scope"),
            ] {
                assert_eq!(failed.attribute(style).unwrap(),
                    format!("If the condition fails after binding s, s goes out of scope. {drop}"));
                let expect=format!("When (x.len() &gt; 1) is false, s {end} after the move on L3. On the break at L4, in the if x.len() &gt; 1 branch, s {end}.");
                assert_eq!(dot.attribute(style).unwrap(), expect);
            }
        });
    }
}

const GUARDWHILE: &str = r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        if x.len() > 1 { break; }
        v.push(x);
    }
    v.clear();
}
"#;

const DROPCHAIN: &str = r#"fn f(a: Option<String>, c: bool, k: bool) {
    if let Some(x) = a && c && k {
        drop(x);
    }
    let y = 0;
}
"#;

#[test]
fn move_into_call_follows_false_exit_test() {
    // bb9 tests _15 = Gt(move _16, const 1_usize). The true leg
    // drops _13, the false leg moves it to _21 for Vec::push.
    // A use of x before push is accepted, one after it is E0382.
    inspect("guardwhile", GUARDWHILE, |doc| {
        let dot = at(doc, "x@L5:dot:move");
        assert_eq!(
            dot.attribute(replay::TEXT),
            Some("When (x.len() &gt; 1) is false, x’s resource has moved into push. You can’t use x.")
        );
        assert_eq!(
            dot.attribute(replay::BRIEF),
            Some("When (x.len() &gt; 1) is false, x moved into push. Unusable.")
        );
        let stop = at(doc, "x@L4:dot:exit_path_drop");
        for attr in [replay::TEXT, replay::BRIEF] {
            let text = stop.attribute(attr).unwrap();
            assert!(text.starts_with("In the if x.len() &gt; 1 branch, x goes out of scope."));
            assert!(!text.contains("moved into"));
        }
    });
}
