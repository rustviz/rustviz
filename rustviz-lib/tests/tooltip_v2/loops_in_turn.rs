//! A text on a loop is only about that loop.
use super::{
    replay,
    review_paths::{at, inspect},
    scope_conditions::probe,
};

const TWO: &str = r#"fn two(words: Vec<String>, sizes: &[usize]) -> usize {
    let mut total = 0;
    for word in &words {
        total += word.len();
    }
    for size in sizes {
        println!("{size}");
        total += *size;
    }
    let after = words;
    println!("{}", after.len());
    total
}

fn in_closure() {
    let show = |more: &[String]| {
        for a in more {
            println!("{a}");
        }
        for b in more {
            println!("{b}");
        }
    };
    show(&[]);
}
"#;

#[test]
fn a_finished_loop_is_not_told_on_the_next_one() {
    // Nothing the first loop did can be a condition of the second: a value
    // set in its body isn't there, one set between the loops always is.
    let loops = |body: &str, between: &str| {
        format!("pub fn f(v: &[i32]) {{ let x; for _ in v {{ {body} }} {between} for _ in v {{ println!(\"{{}}\", x); }} }}")
    };
    probe(&loops("", "x = 1;"), None);
    probe(&loops("x = 1; break;", ""), Some("E0381"));
    inspect("two", TWO, |doc| {
        for (id, text) in [
            (
                "size@L6:dot:acquire",
                "On each pass, size now holds the immutable reference copied from the iterator’s next item.",
            ),
            ("size@L9:dot:ref_go_out_of_scope", "On each pass, size goes out of scope."),
            (
                "words@L10:dot:move",
                "words’s resource has moved to after. You can’t use words. This Vec value isn’t Copy.",
            ),
            (
                "after@L11:dot:static_lend+static_reacquire",
                "After the loop, the immutable borrow of after ends when len returns.",
            ),
            ("after@L13:dot:owner_go_out_of_scope", "after goes out of scope. Its resource is dropped."),
            ("b@L22:dot:ref_go_out_of_scope", "On each pass, b goes out of scope."),
        ] {
            assert_eq!(at(doc, id).attribute(replay::TEXT), Some(text), "{id}");
        }
        for node in doc.descendants() {
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = node.attribute(attr).unwrap_or("");
                for wrong in ["another ends", "both iterators", "another iterator"] {
                    assert!(!words.contains(wrong), "{words}");
                }
            }
        }
    });
}

#[test]
fn an_inner_loop_still_needs_an_item_of_the_outer_one() {
    inspect(
        "nested",
        "fn f(rows: &[Vec<String>]) {\n    for row in rows {\n        for cell in row {\n            println!(\"{cell}\");\n        }\n    }\n}\n",
        |doc| {
            let node = at(doc, "cell@L3:dot:acquire");
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = node.attribute(attr).unwrap();
                assert!(words.starts_with("When both loops get items, "), "{words}");
            }
        },
    );
}
