//! A variant without fields has nothing to drop.
use super::{
    replay,
    review_paths::inspect,
    scope_conditions::probe,
};

const PROBLEM: &str = r#"#[derive(Debug)]
enum Problem {
    Missing,
    Bad(String),
}

fn check(n: u32) -> Result<u32, Problem> {
    if n == 0 {
        Err(Problem::Missing)
    } else {
        Err(Problem::Bad(String::from("bad")))
    }
}

fn catch_missing(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(Problem::Bad(text)) => println!("{text}"),
        Err(error) => println!("{error:?}"),
    }
}

fn catch_bad(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(Problem::Missing) => println!("none"),
        Err(error) => println!("{error:?}"),
    }
}

fn catch_any(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(error) => println!("{error:?}"),
    }
}
"#;

fn end<'a>(doc: &'a roxmltree::Document<'_>, start: &str) -> [&'a str; 2] {
    let mut found = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with(start)));
    let node = found.next().unwrap_or_else(|| panic!("missing {start}"));
    assert!(found.next().is_none(), "ambiguous {start}");
    [replay::TEXT, replay::BRIEF].map(|attr| node.attribute(attr).unwrap())
}

#[test]
fn the_arm_that_only_missing_reaches_drops_nothing() {
    // rustc's match check: behind the Bad arm only Missing is left, and it
    // has no field to bind.
    let rest = |pattern: &str| {
        format!(
            "pub enum P {{ Missing, Bad(String) }} pub fn f(r: Result<u32, P>) {{ match r {{ Ok(_) => (), Err(P::Bad(_)) => (), {pattern} => () }} }}"
        )
    };
    probe(&rest("Err(P::Missing)"), None);
    probe(&rest("Err(P::Missing(_))"), Some("E0532"));
    inspect("problem", PROBLEM, |doc| {
        let [text, brief] = end(doc, "error@b4_p0@L19:dot:");
        assert!(
            text.ends_with("error goes out of scope. Missing has no fields to drop."),
            "{text}"
        );
        assert!(!text.contains("resource is dropped"), "{text}");
        assert!(!brief.contains("resource dropped") && !brief.contains("resource is dropped"), "{brief}");
    });
}

#[test]
fn a_variant_with_a_field_and_an_unknown_one_still_drop() {
    inspect("problem", PROBLEM, |doc| {
        for mark in ["error@b5_p1@L27:dot:", "error@b6_p2@L34:dot:"] {
            let [text, _] = end(doc, mark);
            assert!(!text.contains("no fields to drop"), "{text}");
            assert!(text.contains("dropped"), "{text}");
        }
    });
}
