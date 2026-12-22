//! An arm every path of which leaves through an `if` or `match` nested in it
//! never reaches the end of its own branch: no line goes from it to that join.
use super::{
    break_track::{dots, pieces, routed},
    *,
};

/// Whether a line of the column goes straight down from its dot on `row`.
fn goes_down(d: &Document<'_>, var: &str, row: usize) -> bool {
    let from = dots(d, var, row);
    let &[(x, y)] = from.as_slice() else {
        panic!("{var} L{row}: {from:?}")
    };
    pieces(d, var)
        .iter()
        .any(|(a, b, _)| (a.0 - x).abs() < 1. && (b.0 - x).abs() < 1. && a.1 < y + 2. && b.1 > y + 12.)
}

#[test]
fn nested_exits_of_an_undivided_if() {
    inspect_turn(
        "nested_breaks",
        r#"fn inner(a: bool, b: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            if b {
                println!("b");
                break;
            } else {
                break;
            }
        }
        n += 1;
        if n > 9 {
            break;
        }
    }
    drop(s);
    n
}
"#,
        |d| {
            routed(d, "s", 12, 19, "full_privilege");
            assert!(!goes_down(d, "s", 12));
        },
    );
}

#[test]
fn nested_exits_of_a_divided_if() {
    inspect_turn(
        "nested_divided",
        r#"fn nested(a: bool, b: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            if b {
                println!("b {}", s);
                break;
            } else {
                println!("c {}", s);
                break;
            }
        }
        if n > 9 {
            break;
        }
    }
    drop(s);
    n
}
"#,
        |d| {
            // The arm ends where the inner `if` parts it.
            assert!(!goes_down(d, "s", 8));
            routed(d, "s", 10, 19, "full_privilege");
            routed(d, "s", 13, 19, "full_privilege");
        },
    );
}

// Control: a path that leaves only a block written in the arm goes on in it.
#[test]
fn nested_exits_that_stay_in_the_arm() {
    inspect_turn(
        "stays_in_the_arm",
        r#"fn stays(a: bool, x: bool, y: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            'b: {
                if x {
                    println!("x {}", s);
                    break 'b;
                }
                if y {
                    println!("y {}", s);
                    return 1;
                } else {
                    println!("z");
                    return 2;
                }
            }
            println!("on {}", s);
        }
        if n > 9 {
            break;
        }
    }
    drop(s);
    n
}
"#,
        |d| {
            routed(d, "s", 11, 20, "full_privilege");
            assert!(goes_down(d, "s", 21));
        },
    );
}
