//! When the precise path is long, the action still needs to fit on
//! the original mark. Keep every earlier test in both styles.
use super::*;

fn pair(svg: &str, key: &str, lead: &str, full: &str, short: &str) {
    let d = Document::parse(svg).unwrap();
    let mark = d
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|s| s.starts_with(key))
                && n.attribute(replay::TEXT)
                    .is_some_and(|w| w.contains(&format!("{lead}{full}")))
        })
        .unwrap_or_else(|| panic!("{key} {lead}{full}"));
    assert!(mark
        .attribute(replay::BRIEF)
        .unwrap()
        .contains(&format!("{lead}{short}")));
}

#[test]
fn both_fields_of_the_option_are_moved_after_the_test() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_with_census(d.path(), "let_else_holder_return_1458", true);
    for which in ["first", "second"] {
        let sentence =
            format!("the {which} field of the Some part of pr moved out. You can’t use all of pr.");
        pair(
            &svg,
            "pr@L44:dot:",
            "When c is true and matching Some, ",
            &sentence,
            &sentence,
        );
    }
}

#[test]
fn guard_loan_after_continue_keeps_the_previous_test() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "matching_guard",
        r#"enum Message {Text(String),Pair(String,String)}
pub fn f(v: Vec<String>, s: String) {
    for e in v {
        if s.len() > 1 { continue; }
        let packet = Box::new(if e.len()>2 { Message::Text(e) } else { Message::Pair(e,String::new()) });
        match *packet {
            Message::Text(item) if !item.is_empty() => drop(item),
            Message::Pair(ref item, _) => println!("{item}"),
            _ => (),
        }
    }
}"#,
        true,
    );
    let action =
        "the guard borrows the Text part of *packet immutably for item, preventing reassignment.";
    pair(
        &svg,
        "packet@L7:dot:",
        "On each pass where (s.len() &gt; 1) is false and matching Text, ",
        action,
        action,
    );
}

#[test]
fn both_input_lifetimes_keep_their_condition() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "returned_lifetime",
        r#"fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
pub fn f(s: String, s2: String, s3: String) {
    if s2.len() > 1 {
        drop(s);
    } else if s.len() > 1 {
        let r2 = longest(&s2,&s3);
        println!("{r2}");
    }
}"#,
        true,
    );
    let action = "longest ties both inputs (from s2 and s3) to its result by lifetime.";
    pair(
        &svg,
        "r2@L8:dot:",
        "When (s2.len() &gt; 1) is false and s.len() &gt; 1, ",
        &format!("r2 now holds an immutable reference. {action}"),
        &format!("r2 gets an immutable reference. {action}"),
    );
}

#[test]
fn both_fields_moved_after_a_pair_of_tests() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "two_moved_fields",
        r#"struct Pair { a:String, b:String }
pub fn f(s3: String,s4: String) {
    let p = Pair{a:String::new(),b:String::new()};
    let s = p.b;
    if s3.len() > 1 {
        drop(s3);
    } else if s4.len() > 1 {
        let arr = [p.a, s3.clone()];
        drop(arr);
    }
    drop(s);
}"#,
        true,
    );
    pair(
        &svg,
        "p@L8:dot:",
        "When (s3.len() &gt; 1) is false and s4.len() &gt; 1, ",
        "all fields moved. You can’t use p or any field as a value.",
        "all fields moved out of p. No value left to read.",
    );
}
#[test]
fn lifetime_parameters_do_not_depend_on_the_callers_branch() {
    super::review_paths::inspect(
        "signature_condition",
        include_str!(
            "../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_34_arrow_along_leg.rs"
        ),
        |doc| {
            let dot = super::review_paths::at(doc, "r3@L12:dot:acquire+loan_end");
            for style in [replay::TEXT, replay::BRIEF] {
                let words = dot.attribute(style).unwrap();
                assert!(words.contains("When r.is_empty() is true, r3"), "{words}");
                for input in ["a", "b"] {
                    let start = if style == replay::TEXT {
                        format!(". In longest’s signature, {input} (from s) shares a lifetime")
                    } else {
                        format!(". longest ties {input} (from s) to its result by lifetime.")
                    };
                    assert!(words.contains(&start), "{words}");
                }
            }
        },
    );
}
