//! Accepted and rejected borrows inside and outside the corresponding
//! expressions are replayed by review83-probes.py. Pin the displayed gap
//! in both hover styles, including the surviving lead-in to a call.
use super::{
    replay,
    review_paths::{at, inspect},
};

fn capture(source: &str, name: &str, mark: &str, who: &str) {
    inspect(name, source, |doc| {
        let gap = at(doc, mark);
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = gap.attribute(attr).unwrap();
            assert!(
                words.to_lowercase().contains("closure")
                    && words.contains(who)
                    && words.contains("outside the closure"),
                "{words}"
            );
        }
    });
}

#[test]
fn mutable_capture_through_a_reference() {
    // capin's &mut *s is accepted, capout's push_str fails E0501.
    capture(
        CAPREF,
        "capref",
        "s@L3-4:line:revoked_privilege",
        "reborrows *s mutably on L2",
    );
}

#[test]
fn shadow_after_the_closure_body() {
    // Before the inner shadow, &mut a in the closure is accepted.
    capture(
        SHADOWCAP,
        "shadowcap",
        "a@L3-8:line:revoked_privilege",
        "borrows a from L1 mutably on L2",
    );
}

#[test]
fn mutable_capture_through_two_references() {
    // In the outer MIR, _4 = &mut (**_2) is moved into the closure.
    // The body itself calls String::push through that captured reference.
    capture(
        MUTINNER,
        "mutinner",
        "x@L4-6:line:revoked_privilege",
        "borrows **x mutably on L3",
    );
}

fn after(method: &str, line: usize, range: &str) {
    inspect("twophase", TWOPHASE, |doc| {
        let point = at(doc, &format!("v@L{range}:line:partial_privilege"));
        let words = point.attribute(replay::TEXT).unwrap();
        assert!(
            words.starts_with(&format!(
                "L{line}’s {method} has returned, ending its mutable borrow of v."
            )),
            "{words}"
        );
        assert_eq!(
            point.attribute(replay::BRIEF).unwrap(),
            format!("{method} returned. L{line}’s mutable borrow of v ended.")
        );
        for gap in ["2-3", "7-8"] {
            let point = at(doc, &format!("v@L{gap}:line:partial_privilege"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = point.attribute(attr).unwrap();
                assert!(
                    words.contains("planned mutable borrow")
                        && words.contains("borrow it mutably")
                        && !words.contains("returned"),
                    "{words}"
                );
            }
        }
    });
}

#[test]
fn push_return_ends_the_restriction() {
    // Reborrowing v inside the argument fails E0499. After push it succeeds.
    after("push", 2, "8-9");
}

#[test]
fn clear_return_ends_the_restriction() {
    // Reborrowing v after clear succeeds too. The nearby point of
    // reservation predates activation so cannot describe this gap alone.
    after("clear", 9, "9-10");
}

const CAPREF: &str = r#"fn f(s: &mut String) {
    let mut t = || {
        let n = s.len();
        s.clear();
    };
    t();
    s.push('a');
}
"#;

const SHADOWCAP: &str = r#"fn f(mut a: String) {
    let mut run = || {
        a.clear();
        let a = "hi";
        let n = a.len();
    };
    let a = "abc";
    run();
    let y = a.len();
}
"#;

const TWOPHASE: &str = r#"fn f(mut v: Vec<usize>, c: bool) {
    v.push(
        if c {
            v.len()
        } else {
            v.capacity()
        }
    );
    v.clear();
}
"#;

const MUTINNER: &str = r#"fn f(mut n: &mut String) {
    let x = &mut n;
    let mut t = || {
        x.push('x');
    };
    t();
    n.clear();
}
"#;

// The loan can end on the true switch out of the first comparison
// or on return from the second call, regardless of its result.
#[test]
fn failed_first_literal_test_reaches_a_different_comparison() {
    inspect(
        "i95tests",
        r#"fn compare(s: String) {
    match s.as_str() {
        "hi" | "ab" => {}
        _ => {}
    }
}
"#,
        |doc| {
            for key in [replay::TEXT, replay::BRIEF] {
                let a = at(doc, "s@L3:dot:conditional_release")
                    .attribute(key)
                    .unwrap();
                let b = at(doc, "s@L3:dot:static_reacquire+branch")
                    .attribute(key)
                    .unwrap();
                assert_eq!(
                    a,
                    r#"The immutable borrow of s ends if &quot;hi&quot; matches and continues to the comparison with &quot;ab&quot; otherwise."#
                );
                assert_eq!(
                    b,
                    r#"When &quot;hi&quot; does not match, the immutable borrow of s ends when the comparison with &quot;ab&quot; returns."#
                );
            }
        },
    );
}
