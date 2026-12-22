//! "?" without a line is the one on the reader's own line.
use super::{
    replay,
    review_paths::{at, inspect},
    scope_conditions::probe,
};

const PARTS: &str = "fn first_two(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split(',');
    let x = parts.next()?;
    let y = parts.next()?;
    Some((x, y))
}
";

const NEAR: &str = r#"fn chained(items: &mut Vec<String>) -> Option<usize> {
    let first = items.pop()?;
    let words = vec![first];
    let Some(word) = words.first() else {
        return None;
    };
    let size = word.len();
    match words.get(1) {
        Some(other) => println!("{other}"),
        None => println!("{size}"),
    }
    let last = items.pop()?;
    let count = last.len();
    Some(count)
}

fn in_closure() {
    let add = |text: &str| -> Option<usize> {
        let head = text.chars().next()?;
        let name = String::from(head);
        let copy = name.clone();
        Some(copy.len())
    };
    println!("{:?}", add("a"));
}
"#;

#[test]
fn the_line_is_behind_the_earlier_question() {
    // rustc accepts a value that only the success path of ? assigns: the
    // later line has no other way in.
    probe(
        "pub fn f(a: Option<i32>, b: Option<i32>) -> Option<i32> {\n let x;\n if a? > 0 { x = 1 } else { x = 2 }\n let y = b?;\n Some(x + y)\n}",
        None,
    );
    // Without a return on failure it has one.
    probe(
        "pub fn f(a: Option<i32>) -> i32 {\n let x;\n if let Some(n) = a { x = n; }\n x\n}",
        Some("E0381"),
    );
    inspect("parts", PARTS, |doc| {
        let mark = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-id").is_some_and(|id| id.starts_with("parts@L4:dot:"))
            })
            .collect::<Vec<_>>();
        assert_eq!(mark.len(), 1);
        let words = mark[0].attribute(replay::TEXT).unwrap();
        assert!(
            words.starts_with("next borrows parts mutably (requires mut on parts) until the call returns."),
            "{words}"
        );
        for attr in [replay::TEXT, replay::BRIEF] {
            for mark in doc.descendants().filter(|n| {
                n.attribute("data-rv-id").is_some_and(|id| id.starts_with("parts@L4:"))
            }) {
                let words = mark.attribute(attr).unwrap_or("");
                assert!(!words.contains("? succeeds"), "{words}");
            }
        }
    });
}

#[test]
fn neighbouring_tests_keep_their_own_condition() {
    inspect("near", NEAR, |doc| {
        for (id, text) in [
            // let ... else after the ?
            (
                "words@L4:dot:static_reacquire",
                "When Rust matches None, the immutable borrow of words ends here.",
            ),
            (
                "words@L7:dot:static_reacquire",
                "When Rust matches Some, the immutable borrow of words ends when len returns.",
            ),
            // An arm of a later match, and the end of its variable.
            (
                "words@L10:dot:static_reacquire",
                "When matching Some then None, the immutable borrow of words ends here.",
            ),
            (
                "other@L9:dot:acquire+static_lend+static_die+static_reacquire+ref_go_out_of_scope",
                "When both tests match Some, other goes out of scope.",
            ),
            // A closure has its own ?.
            (
                "name@L21:dot:static_lend+static_reacquire",
                "The immutable borrow of name ends when clone returns.",
            ),
            (
                "copy@L22:dot:static_lend+static_reacquire",
                "The immutable borrow of copy ends when len returns.",
            ),
        ] {
            let node = at(doc, id);
            let words = node.attribute(replay::TEXT).unwrap();
            assert!(words.contains(text), "{id}: {words}");
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = node.attribute(attr).unwrap();
                assert!(!words.contains("? succeeds"), "{id}: {words}");
            }
        }
    });
}

#[test]
fn a_try_block_names_the_line_that_decides() {
    // Behind the block both outcomes of L10's ? go on, so that ? still
    // decides whether result is filled here.
    inspect(
        "block",
        include_str!("../../../rustviz-plugin/tests/try_block_drops_1656.rs"),
        |doc| {
            let node = at(doc, "result@L12:dot:acquire");
            let words = node.attribute(replay::TEXT).unwrap();
            assert_eq!(words, "When L10’s ? succeeds, result now holds a ControlFlow.");
            let brief = node.attribute(replay::BRIEF).unwrap();
            assert!(brief.starts_with("When L10’s ? succeeds, "), "{brief}");
        },
    );
}

#[test]
fn a_question_on_the_same_line_still_has_no_number() {
    inspect(
        "same",
        "fn f(items: &mut Vec<String>) -> Option<String> {\n    let first = items.pop()?;\n    Some(first)\n}\n",
        |doc| {
            let node = at(doc, "first@L2:dot:acquire");
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = node.attribute(attr).unwrap();
                assert!(words.contains("When ? succeeds, "), "{words}");
                assert!(!words.contains("L2’s"), "{words}");
            }
        },
    );
}
