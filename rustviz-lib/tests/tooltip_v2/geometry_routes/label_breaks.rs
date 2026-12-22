//! `'a: { if c { break 'a; } s.push(x); }`: a `break` out of a labelled block
//! has a route to the block's end, also in a loop, from a `match` arm, and
//! out of a loop inside the block. No other line leads to x's dashed line.
use super::ends_tests::stroke;
use super::*;

/// The route from the dot of the `break` to the block's end, `by` beside x's
/// own line, and the dashed line from there to the end of x's scope.
fn route(d: &Document<'_>, x: &str, at: usize, by: f64, end: usize, scope: usize) {
    let (from, to) = (
        decision_point(d, &format!("{x}@L{at}:dot:break_jump")),
        decision_point(d, &format!("{x}@L{end}:dot:branch_join")),
    );
    assert_eq!(from.0, to.0, "{x}");
    stroke(d, from, (from.0 + by, from.1 + 10.), false);
    stroke(d, (from.0 + by, from.1 + 10.), (to.0 + by, to.1 - 10.), false);
    stroke(d, (to.0 + by, to.1 - 10.), to, false);
    let out = decision_point(d, &format!("{x}@L{scope}:dot:owner_go_out_of_scope"));
    stroke(d, to, out, true);
}

#[test]
fn labelled_block_in_a_loop() {
    inspect_turn(
        "label_loop",
        r#"fn f(inputs: Vec<String>) {
    let mut bad = Vec::new();
    for input in inputs {
        let value = 'check: {
            if let Ok(n) = input.parse::<i32>() {
                break 'check n;
            }
            bad.push(input);
            0
        };
        println!("{value}");
    }
    println!("{bad:?}");
}
"#,
        |d| route(d, "input", 6, 14., 10, 12),
    );
}

#[test]
fn labelled_block_left_from_a_match_arm() {
    inspect_turn(
        "label_arm",
        r#"fn f(word: String) {
    let mut long = Vec::new();
    'keep: {
        match word.len() {
            0 => break 'keep,
            1 => println!("one"),
            _ => {}
        }
        long.push(word);
    }
    println!("{long:?}");
}
"#,
        |d| route(d, "word", 5, 14., 10, 12),
    );
}

#[test]
fn labelled_block_left_from_a_loop_inside_it() {
    inspect_turn(
        "label_deep",
        r#"fn f(name: String) {
    'all: {
        for i in 0..3 {
            if i > 1 {
                break 'all;
            }
        }
        drop(name);
    }
    println!("end");
}
"#,
        |d| route(d, "name", 5, 14., 9, 11),
    );
}

#[test]
fn labelled_block_in_a_loop_left_from_two_places() {
    inspect_turn(
        "label_two",
        r#"fn f(words: Vec<String>, n: usize) {
    let mut long = Vec::new();
    for word in words {
        'keep: {
            match word.len() {
                0 => break 'keep,
                1 => println!("one"),
                _ => {}
            }
            if n == 2 {
                break 'keep;
            }
            long.push(word);
        }
        println!("next");
    }
    println!("{long:?}");
}
"#,
        |d| {
            route(d, "word", 6, 14., 14, 16);
            route(d, "word", 11, 7., 14, 16);
        },
    );
}

#[test]
fn labelled_block_outside_loops_control() {
    inspect_turn(
        "label_plain",
        r#"fn f(input: String) {
    let mut bad = Vec::new();
    let value = 'check: {
        if let Ok(n) = input.parse::<i32>() {
            break 'check n;
        }
        bad.push(input);
        0
    };
    println!("{value} {bad:?}");
}
"#,
        |d| route(d, "input", 5, 14., 9, 11),
    );
}

/// Two ways to give `value` its value, in a loop: no path runs from the
/// `break`'s to the last expression's, so that one is beside the line.
#[test]
fn last_value_of_a_block_in_a_loop_is_beside_the_line() {
    inspect_turn(
        "label_value",
        r#"fn f(inputs: Vec<String>) {
    for input in inputs {
        let value = 'check: {
            if let Ok(n) = input.parse::<i32>() {
                break 'check n;
            }
            0
        };
        println!("{value}");
    }
}
"#,
        |d| {
            let [first, last, line] = [
                "value@L5:dot:staged_init",
                "value@L7:dot:staged_init",
                "value@L8:dot:acquire",
            ]
            .map(|key| decision_point(d, key).0);
            assert_eq!(first, line);
            assert!((last - line).abs() > 10.);
        },
    );
}
