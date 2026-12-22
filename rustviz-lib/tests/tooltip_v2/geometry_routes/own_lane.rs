//! What happens on one side of a branch is drawn on that side's line, and
//! that line goes on to where the sides meet.
use super::{
    break_track::{Pos, dots, pieces},
    *,
};

/// The column's one dot on `row`, which a line of the column runs through or
/// ends at.
fn on_a_line(d: &Document<'_>, var: &str, row: usize) -> Pos {
    let found = dots(d, var, row);
    let &[at] = found.as_slice() else {
        panic!("{var} L{row}: {found:?}")
    };
    assert!(
        pieces(d, var).iter().any(|(a, b, _)| a.0 == b.0
            && (a.0 - at.0).abs() < 1.
            && a.1 <= at.1 + 1.
            && at.1 - 1. <= b.1),
        "{var} L{row}: no line at {at:?}"
    );
    at
}

#[test]
fn own_lane_of_a_ref_binding() {
    inspect_turn(
        "array_ref",
        r#"fn inspect(rows: [(u8, String); 2]) -> (u8, String) {
    match rows {
        [(lvl @ 1..=3, msg), (_, _)] => (lvl, msg),
        [(lvl, _), (_, ref msg)] => (lvl, msg.clone()),
    }
}
"#,
        |d| {
            on_a_line(d, "rows", 4);
        },
    );
}

#[test]
fn own_lane_of_a_question_mark_in_a_guard() {
    inspect_turn(
        "guard_try",
        r#"fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate? => Some(s),
        _ => None,
    }
}
"#,
        |d| {
            on_a_line(d, "gate", 3);
        },
    );
}

#[test]
fn own_lane_of_a_borrow_that_ends_before_the_guard() {
    inspect_turn(
        "guard_copies",
        r#"fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let q = &s;
    let mut r = &t;
    match Some(1) {
        Some(_) if { r = q; r.len() > 3 } => println!("{}", r),
        _ => println!("{}", r),
    }
}
"#,
        |d| {
            on_a_line(d, "t", 7);
            on_a_line(d, "r", 7);
        },
    );
}

// Control: an arm with neither.
#[test]
fn own_lane_of_a_plain_arm() {
    inspect_turn(
        "plain_arm",
        r#"fn plain(o: Option<String>) -> usize {
    match o {
        Some(ref s) => s.len(),
        None => 0,
    }
}
"#,
        |d| {
            on_a_line(d, "o", 3);
        },
    );
}
