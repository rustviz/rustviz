//! A stored borrow forbids a use of its holder, or of its lender, however
//! it was stored. The line has to say so from the row on where rustc does.
use super::line_styles::{draw, expect, styles};

// Two pushes, one in an `if` and one in a loop: neither is the reason on
// its own. After the move of `queue` a read of `done` is E0505.
fn filled(last: &str) -> String {
    format!(
        r#"fn main() {{
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut other = vec![String::from("iron")];
    let mut done = Vec::new();
    let mut tasks = queue.iter();
    if let Some(first) = tasks.next() {{
        done.push(first);
    }}
    for task in tasks {{
        done.push(task);
    }}
    println!("{{done:?}}");
    {last};
    println!("-");
}}
"#
    )
}

#[test]
fn a_vector_filled_on_several_paths_ends_with_its_lender() {
    expect(
        "held_filled_moved",
        &filled("let archive = queue"),
        "done",
        &[(11, "solid"), (12, "solid"), (13, "dashed"), (14, "dashed")],
    );
}

#[test]
fn a_vector_filled_on_several_paths_outlives_other_moves() {
    expect(
        "held_filled_other",
        &filled("other.push(String::new())"),
        "done",
        &[(11, "solid"), (12, "solid"), (13, "solid"), (14, "solid")],
    );
}

// A new value holds nothing of the old lender: rustc accepts a read again.
#[test]
fn a_new_value_makes_the_holder_usable_again() {
    draw(
        "held_filled_again",
        r#"fn main() {
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut done = Vec::new();
    for task in queue.iter() {
        done.push(task.as_str());
    }
    println!("{done:?}");
    let archive = queue;
    println!("{}", archive.len());
    done = vec!["none"];
    println!("{done:?}");
}
"#,
        |d| {
            assert_eq!(styles(d, "done", 7, 17.), ["solid"]);
            assert_eq!(styles(d, "done", 8, 17.), ["dashed"]);
            assert_eq!(styles(d, "done", 9, 17.), ["dashed"]);
            assert_eq!(styles(d, "done", 10, 17.), ["solid"]);
        },
    );
}

// `vr` is declared outside the arm, `word` inside it.
fn inner(lent: &str) -> String {
    format!(
        r#"fn main() {{
    let found = Some(String::from("abc"));
    let outer = String::from("x");
    let mut vr = vec!["-"];
    if let Some(word) = found {{
        vr.push({lent}.as_str());
        println!("{{word}}");
    }}
    println!("-");
    println!("{{outer}}");
}}
"#
    )
}

#[test]
fn a_holder_ends_with_a_lender_that_goes_out_of_scope() {
    expect("held_scope", &inner("word"), "vr", &[(8, "dashed"), (9, "dashed")]);
    expect("held_scope_other", &inner("outer"), "vr", &[(8, "solid"), (9, "solid")]);
}

// One line passes both arms. rustc still takes a use of `vr` in the `None`
// arm; after the `match` it takes none, whichever arm ran.
#[test]
fn a_line_beside_two_arms_changes_where_they_meet() {
    draw(
        "held_scope_arms",
        r#"fn main() {
    let found = Some(String::from("abc"));
    let mut vr = vec!["-"];
    match found {
        Some(word) => {
            vr.push(word.as_str());
        }
        None => {
            println!("none");
        }
    }
    println!("-");
}
"#,
        |d| {
            for row in [6, 7, 8, 9, 10] {
                assert_eq!(styles(d, "vr", row, 17.), ["solid"], "below L{row}");
            }
            assert_eq!(styles(d, "vr", 11, 17.), ["dashed"]);
            assert_eq!(styles(d, "vr", 12, 17.), ["dashed"]);
            let said = d.descendants().filter_map(|n| n.attribute("data-tooltip-text")).any(|t| {
                let t = t.split(['<', '>']).step_by(2).collect::<String>();
                t.contains("after the match. It may still borrow from word, which goes out of scope on L7.")
            });
            assert!(said, "no words about word");
        },
    );
}

// The assignment ends the use of `label.name` until `label` gets a new
// value, all in one arm. Without an `else` nothing else is beside it.
#[test]
fn a_holder_that_gets_a_new_value_in_the_same_arm() {
    draw(
        "held_if",
        r#"struct Tag {
    size: u32,
}

fn main() {
    let mut left = Tag { size: 1 };
    let right = Tag { size: 2 };
    let mut label = &left;
    if right.size > 1 {
        left.size = 5;
        label = &right;
    }
    println!("{}", label.size);
}
"#,
        |d| {
            assert_eq!(styles(d, "label.size", 10, 17.)[0], "dashed");
            assert_eq!(styles(d, "label.size", 12, 17.), ["hollow"]);
        },
    );
}

