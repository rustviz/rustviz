//! Lanes of paths that leave a loop, or that no pass runs: each is drawn as
//! far as MIR has an edge for it, and its marks are on it.
use super::geometry_routes::break_track;
use super::line_styles::{draw, styles};
use roxmltree::Document;

fn columns(d: &Document<'_>, var: &str, row: usize) -> Vec<f64> {
    break_track::dots(d, var, row).into_iter().map(|(x, _)| x).collect()
}

// `Some(_)` drops the popped value before `continue`, the other two arms
// `break`. No edge takes the value past the `match`.
#[test]
fn a_temporary_ends_in_the_arms_that_all_leave() {
    draw(
        "loop_match_leaves",
        r#"fn next_long(words: &mut Vec<String>) -> Option<String> {
    let result = loop {
        match words.pop() {
            Some(word) if word.len() > 4 => break Some(word),
            Some(_) => continue,
            None => break None,
        }
    };
    println!("{} left", words.len());
    result
}
"#,
        |d| {
            assert_eq!(styles(d, "(temporary)", 4, 17.).len(), 2, "below L4");
            assert_eq!(styles(d, "(temporary)", 5, 17.).len(), 1, "below L5");
            for row in [6, 7, 8] {
                assert!(styles(d, "(temporary)", row, 17.).is_empty(), "below L{row}");
            }
            for row in [7, 8] {
                assert!(columns(d, "(temporary)", row).is_empty(), "a mark on L{row}");
            }
        },
    );
    // Where an arm goes on to the end of the pass with the value, the line
    // does too.
    draw(
        "loop_match_goes_round",
        r#"fn main() {
    let words = vec![String::from("a"), String::from("bcd")];
    let mut left = words.len();
    let word = String::from("x");
    loop {
        match left {
            0 => break,
            1 => println!("{word}"),
            _ => println!("-"),
        }
        left -= 1;
    }
    println!("{word}");
}
"#,
        |d| {
            // The lane of `break`, and the pass that goes on.
            for row in [10, 11] {
                assert_eq!(styles(d, "word", row, 17.), ["hollow", "hollow"], "below L{row}");
            }
        },
    );
}

// `seconds` never gets a value where `return` runs. Its mark says so, and
// belongs in that arm's lane, not in the one of `1`.
#[test]
fn a_leaving_arm_has_its_mark_in_its_own_lane() {
    draw(
        "loop_own_mark",
        r#"fn next_state(log: &str, light: u8) -> String {
    let mut line = String::from(log);
    let seconds = match light {
        0 => 30,
        1 => 5,
        _ => return line,
    };
    line.push_str(" on");
    println!("{seconds}");
    line
}
"#,
        |d| {
            let (zero, one, other) = (columns(d, "seconds", 4), columns(d, "seconds", 5), columns(d, "seconds", 6));
            assert_eq!((zero.len(), one.len(), other.len()), (1, 1, 1));
            assert_eq!(other[0] - one[0], one[0] - zero[0], "{other:?} beside {one:?}");
        },
    );
}

// A `while` whose test is false runs none of the body's rows.
#[test]
fn the_way_past_a_while_loop_is_grey() {
    draw(
        "loop_while_and",
        r#"fn main() {
    let mut digits = vec![7, 0, 0];
    let mut removed = 0;
    while digits.len() > 1 && digits.ends_with(&[0]) {
        digits.pop();
        removed += 1;
    }
    println!("{digits:?} {removed}");
}
"#,
        |d| {
            for row in [5, 6] {
                assert_eq!(styles(d, "digits", row, 17.), ["solid", "dashed"], "below L{row}");
            }
            assert_eq!(styles(d, "digits", 7, 17.), ["solid"]);
        },
    );
    draw(
        "loop_while_let_label",
        r#"fn main() {
    let mut boxes = vec![vec![String::from("pen")], vec![String::from("key")]];
    let mut found = Vec::new();
    'search: while let Some(items) = boxes.pop() {
        for item in items {
            if item == "key" {
                found.push(item);
                break 'search;
            }
        }
    }
    println!("{found:?}");
}
"#,
        |d| {
            for row in [5, 7] {
                assert_eq!(styles(d, "found", row, 17.), ["solid", "dashed"], "below L{row}");
            }
            assert_eq!(styles(d, "found", 12, 17.), ["solid"]);
        },
    );
}

// The `break` meets the way out at the loop's end, on the row and its mark.
#[test]
fn a_break_lane_ends_on_the_mark_of_the_loops_end() {
    draw(
        "loop_break_lands",
        r#"fn main() {
    let mut seats = vec![1, 0, 1, 0];
    for seat in seats.iter_mut() {
        if *seat == 0 {
            *seat = 1;
            break;
        }
    }
    seats.push(0);
    println!("{seats:?}");
}
"#,
        |d| break_track::routed(d, "seats", 6, 8, "full_privilege"),
    );
}
