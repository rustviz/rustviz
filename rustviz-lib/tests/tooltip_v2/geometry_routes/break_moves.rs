//! `if a { break 'out Some(if b { x } else { y }); }` moves x only on the way
//! out. The mark is on the `break`'s route, and x's own line goes on usable.
use super::ends_tests::stroke;
use super::*;

fn on_route(d: &Document<'_>, mark: &str, start: &str, meet: &str) {
    let (at, from, to) = (decision_point(d, mark), decision_point(d, start), decision_point(d, meet));
    assert_eq!(from.0, to.0, "{mark}");
    assert!((at.0 - from.0).abs() > 10., "{mark} {at:?}");
    stroke(d, (from.0, at.1 - 10.), at, false);
    stroke(d, at, (at.0, to.1 - 10.), true);
    stroke(d, (at.0, to.1 - 10.), to, true);
    stroke(d, from, to, false);
}

#[test]
fn break_move_leaves_with_the_break() {
    inspect_turn(
        "break_move",
        r#"fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let z = 'out: {
        if a { break 'out Some(if b { x } else { y }); }
        None
    };
    drop(z);
}
"#,
        |d| {
            for v in ["x", "y"] {
                on_route(
                    d,
                    &format!("{v}@L3:dot:move+branch_join+break_jump"),
                    &format!("{v}@L1:dot:init_ref_param"),
                    &format!("{v}@L5:dot:branch_join"),
                );
            }
        },
    );
}

#[test]
fn break_move_behind_either_of_two_tests() {
    inspect_turn(
        "break_move_or",
        r#"fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let z = 'out: {
        if b || a { break 'out Some(if b { x } else { y }); }
        None
    };
    drop(z);
}
"#,
        |d| {
            on_route(
                d,
                "x@L3:dot:move+branch_join+break_jump",
                "x@L1:dot:init_ref_param",
                "x@L5:dot:branch_join",
            )
        },
    );
}

#[test]
fn break_lane_shows_what_its_inner_arms_left() {
    inspect_turn(
        "break_move_lane",
        r#"fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let z = 'out: {
        if a {
            break 'out Some(if b { x } else { y });
        }
        None
    };
    drop(z);
}
"#,
        |d| {
            let at = decision_point(d, "x@L4:dot:move+branch_join+break_jump");
            let to = decision_point(d, "x@L7:dot:branch_join");
            stroke(d, at, (at.0, to.1 - 10.), true);
        },
    );
}

#[test]
fn break_that_always_moves_ends_on_its_spur_control() {
    inspect_turn(
        "break_move_all",
        r#"fn run(a: bool, y: Vec<u8>) {
    let z = 'out: {
        if a { break 'out Some(y); }
        None
    };
    drop(z);
}
"#,
        |d| {
            let at = decision_point(d, "y@L3:dot:exit_path_move");
            let line = decision_point(d, "y@L1:dot:init_ref_param");
            assert!((at.0 - line.0).abs() > 10.);
        },
    );
}
