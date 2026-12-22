//! A scope that ends only where the function is left early doesn't end the
//! line that goes on. Its dot has a short line of its own.
use super::arm_lanes::{centre, inspect, leads};
use super::*;

fn spur(d: &Document<'_>, before: &str, exit: &str, after: &str) {
    assert!(leads(d, before, exit), "{exit} hangs loose");
    assert!(leads(d, before, after), "{before} doesn't go on to {after}");
    assert!(!leads(d, exit, after), "the line goes on through {exit}");
    assert_eq!(centre(d, before).0, centre(d, after).0);
    assert_ne!(centre(d, exit).0, centre(d, after).0);
}

#[test]
fn exit_of_a_moved_owner_and_its_field() {
    inspect("exit_of_a_moved_owner_and_its_field", r#"struct Parcel {
    label: Option<String>,
    weight: u32,
}
fn ship(parcel: Parcel) -> String {
    let Some(label) = parcel.label else {
        return format!("no label, {}kg", parcel.weight);
    };
    if parcel.weight > 20 {
        return String::from("too heavy");
    }
    label
}
fn main() {
    let p = Parcel { label: Some(String::from("Oslo")), weight: 5 };
    println!("{}", ship(p));
}
"#, |d| {
        spur(d, "parcel@L5:dot:init_ref_param", "parcel@L7:dot:exit_path_scope_end", "parcel@L8:dot:move");
        spur(d, "parcel@L8:dot:move", "parcel@L10:dot:exit_path_scope_end", "parcel@L13:dot:owner_go_out_of_scope");
        spur(d, "parcel.label@L5:dot:acquire", "parcel.label@L7:dot:exit_path_scope_end", "parcel.label@L8:dot:move+branch_join");
        spur(d, "parcel.label@L8:dot:move+branch_join", "parcel.label@L10:dot:exit_path_scope_end", "parcel.label@L13:dot:owner_go_out_of_scope");
    });
}

#[test]
fn exit_of_a_copy_at_a_question_mark() {
    inspect("exit_of_a_copy_at_a_question_mark", r#"use std::num::ParseIntError;
fn total(a: &str, b: &str) -> Result<i32, ParseIntError> {
    let first = a.parse::<i32>()?;
    let second = b.parse::<i32>()?;
    let sum = first + second;
    Ok(sum)
}
fn main() {
    let input = String::from("7");
    match total(&input, "x") {
        Ok(n) => println!("{n}"),
        Err(e) => println!("bad: {e}"),
    }
    println!("{input}");
}
"#, |d| {
        spur(d, "first@L3:dot:acquire+copy", "first@L4:dot:exit_path_scope_end", "first@L5:dot:duplicate");
    });
}

#[test]
fn exit_beside_a_field_behind_a_reference() {
    inspect("exit_beside_a_field_behind_a_reference", r#"struct Song {
    title: String,
    artist: String,
}
impl Song {
    fn rename(&mut self, title: String) -> bool {
        if title.is_empty() {
            return false;
        }
        self.title = title;
        true
    }
}
fn main() {
    let mut song = Song { title: String::from("Help"), artist: String::from("Beatles") };
    let ok = song.rename(String::from("Yesterday"));
    if ok {
        song.artist = String::from("The Beatles");
    }
    let Song { title, artist } = song;
    println!("{title} by {artist}");
}
"#, |d| {
        spur(d, "self.title@L6:dot:acquire", "self.title@L8:dot:exit_path_scope_end", "self.title@L10:dot:acquire+owner_drop_at_reassign");
    });
}

#[test]
fn exit_that_returns_a_copy() {
    inspect("exit_that_returns_a_copy", r#"#[derive(Debug)]
enum AppError {
    Parse(String),
    Negative(i32),
}
fn age(text: &str) -> Result<i32, AppError> {
    let n = text.parse::<i32>().map_err(|e| AppError::Parse(e.to_string()))?;
    if n < 0 {
        return Err(AppError::Negative(n));
    }
    Ok(n)
}
fn main() {
    let r = age("-4");
    if let Err(AppError::Negative(n)) = &r {
        println!("negative {n}");
    }
    println!("{r:?}");
}
"#, |d| {
        spur(d, "n@b3_p0@L8:dot:duplicate", "n@b3_p0@L9:dot:duplicate+exit_path_scope_end", "n@b3_p0@L11:dot:duplicate");
    });
}

// The row plan places this `return`'s departure below its own line.
#[test]
fn exit_inside_a_loop_leaves_from_its_own_line() {
    inspect(
        "exit_inside_a_loop_leaves_from_its_own_line",
        include_str!("../../../rustviz-plugin/tests/shapes/v13b_f08_return_in_loop_in_arm.rs"),
        |d| {
            let (moved, exit) = ("cmd@L9:dot:move", "cmd@L16:dot:exit_path_scope_end");
            assert!(leads(d, moved, exit), "{exit} hangs loose");
            assert_ne!(centre(d, moved).0, centre(d, exit).0);
        },
    );
}

// Book: the copy of `i` for the slice happens on the way out only. Its call
// stays at the left.
#[test]
fn exit_that_copies_into_a_call() {
    inspect(
        "exit_that_copies_into_a_call",
        include_str!("../../../rustviz-plugin/tests/book/c4_09_first_word_str.rs"),
        |d| {
            let (start, exit) = ("i@L3:dot:acquire", "i@L5:dot:duplicate+exit_path_scope_end");
            spur(d, start, exit, "i@L7:dot:owner_go_out_of_scope");
            assert!(centre(d, exit).0 < centre(d, start).0);
        },
    );
}

// A pass that ends at a `break` or a `continue` leaves the line too. The
// line itself goes on to the rest of the loop's body.
#[test]
fn exit_at_a_break_has_its_own_line() {
    inspect(
        "exit_at_a_break_has_its_own_line",
        include_str!("../../../rustviz-plugin/tests/book/m_10_for_range_break.rs"),
        |d| {
            let (test, exit) = ("i@L4:dot:duplicate", "i@L5:dot:exit_path_scope_end");
            assert!(leads(d, test, exit), "{exit} hangs loose");
            assert_ne!(centre(d, test).0, centre(d, exit).0);
        },
    );
}
