//! The borrow that ends at a loop variable can be an older one.
use super::{
    replay,
    review_paths::{at, inspect},
    scope_conditions::probe,
};

const NEAR: &str = r#"fn by_arm(words: &[String]) {
    let mut last = &words[0];
    for word in words {
        match word.len() {
            0 => println!("empty"),
            _ => last = word,
        }
    }
    println!("{last}");
}

fn in_closure() {
    let show = |list: &[String]| {
        let mut previous = &list[0];
        for word in list {
            if word != previous {
                previous = word;
            }
        }
        println!("{previous}");
    };
    show(&[String::new()]);
}

fn by_while(words: Vec<String>) {
    let mut last = &words[0];
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word > last {
            last = word;
        }
        at += 1;
    }
    println!("{last}");
}
"#;

const SENTENCE: &str = " kept from an earlier pass ends here.";

fn dot<'a, 's>(doc: &'a roxmltree::Document<'s>, start: &str) -> roxmltree::Node<'a, 's> {
    let mut found = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with(start)));
    let node = found.next().unwrap_or_else(|| panic!("missing {start}"));
    assert!(found.next().is_none(), "ambiguous {start}");
    node
}

#[test]
fn the_older_borrow_ends_when_its_keeper_is_reassigned() {
    // Two passes written out. previous keeps the borrow of the first word
    // until it is assigned, and not after.
    let pass = |late: &str, early: &str| {
        format!(
            "pub fn f(mut a: String, b: String) {{ let mut previous = &a; {early} previous = &b; {late} println!(\"{{previous}}\"); }}"
        )
    };
    probe(&pass("a.push('x');", ""), None);
    probe(&pass("", "a.push('x'); println!(\"{previous}\");"), Some("E0502"));
    inspect(
        "words",
        r#"fn main() {
    let line = String::from("so very very good");
    let mut previous = "";
    for word in line.split(' ') {
        if word == previous {
            continue;
        }
        println!("{word}");
        previous = word;
    }
}
"#,
        |doc| {
            let node = at(doc, "word@L7:dot:static_reacquire");
            assert_eq!(
                node.attribute(replay::TEXT),
                Some("On each pass where (word == previous) is false, the borrow that previous kept from an earlier pass ends here.")
            );
            let brief = node.attribute(replay::BRIEF).unwrap();
            assert!(!brief.contains("present"), "{brief}");
        },
    );
    inspect("near", NEAR, |doc| {
        for (id, keeper) in [
            ("word@b3_p0@L6:dot:", "last"),
            ("word@b5_p1@L16:dot:", "previous"),
            ("word@b6_p2@L29:dot:", "last"),
        ] {
            let node = dot(doc, id);
            let words = node.attribute(replay::TEXT).unwrap();
            assert!(words.contains(&format!("the borrow that {keeper}{SENTENCE}")), "{id}: {words}");
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = node.attribute(attr).unwrap();
                assert!(!words.contains("if present") && !words.contains("here present"), "{id}: {words}");
                assert!(!words.contains("borrow of *word ends"), "{id}: {words}");
            }
        }
    });
}

#[test]
fn a_cursor_keeps_the_borrow_it_walks_through() {
    inspect(
        "cursor",
        include_str!("../../../rustviz-plugin/tests/cursor_cons_ref_2023.rs"),
        |doc| {
            let node = at(doc, "cur@L10:dot:hold_end+static_reacquire+static_die");
            assert_eq!(
                node.attribute(replay::TEXT),
                Some("After the loop ends on Nil, the borrow that cur kept from an earlier pass ends here.")
            );
            assert!(!node.attribute(replay::BRIEF).unwrap().contains("present"));
        },
    );
}

#[test]
fn a_borrow_from_this_pass_is_not_an_older_one() {
    // No variable carries anything over: the pass borrows and ends it.
    inspect(
        "own",
        "fn f(words: &[String]) {\n    for word in words {\n        let size = word.len();\n        println!(\"{size}\");\n    }\n}\n",
        |doc| {
            let node = dot(doc, "word@L3:dot:");
            let words = node.attribute(replay::TEXT).unwrap();
            assert!(words.contains("word ends when len returns."), "{words}");
            for node in doc.descendants() {
                for attr in [replay::TEXT, replay::BRIEF] {
                    assert!(!node.attribute(attr).unwrap_or("").contains("earlier pass"));
                }
            }
        },
    );
}
