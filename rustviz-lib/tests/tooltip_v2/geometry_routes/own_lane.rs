//! What happens on one side of a branch is drawn on that side's line, and
//! that line goes on to where the sides meet.
use super::{
    break_track::{Pos, dots, pieces},
    later_tests::leads,
    zero_pass::past_the_body,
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

/// The id of the column's one dot on `row`.
fn id_on(d: &Document<'_>, var: &str, row: usize) -> String {
    let start = format!("{var}@L{row}:dot:");
    let mut ids = d
        .descendants()
        .filter_map(|n| n.attribute("data-rv-id"))
        .filter(|id| id.starts_with(&start));
    let id = ids.next().unwrap_or_else(|| panic!("no {start}"));
    assert_eq!(ids.next(), None);
    id.to_owned()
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

#[test]
fn own_lane_beside_the_arm_that_ends_the_reference() {
    inspect_turn(
        "one_side_uses",
        r#"fn run(mut o: Option<String>, flag: bool) -> Option<usize> {
    let m = o.as_mut().unwrap();
    if flag {
        let s2 = match o {
            Some(y) if y.len() > 1 => y,
            Some(_) => String::new(),
            None => String::new(),
        };
    } else {
        m.push_str("ab");
    }
    Some(0)
}
"#,
        |d| {
            // The way into the `else` parts above the mark where the first
            // arm ends it.
            let (ends, used) = (id_on(d, "m", 3), id_on(d, "m", 10));
            assert!(leads(d, &id_on(d, "m", 2), &used, &[&ends]));
            // Its own line has nothing where the first arm ended it.
            let (x, _) = dots(d, "m", 3)[0];
            let (_, y) = dots(d, "o", 5)[0];
            assert!(
                !pieces(d, "m")
                    .iter()
                    .any(|(a, b, _)| a.0 == b.0 && (a.0 - x).abs() < 1. && a.1 < y && y < b.1)
            );
        },
    );
}

#[test]
fn own_lane_past_an_arm_that_uses_the_reference() {
    inspect_turn(
        "used_then_ended",
        r#"fn see(_: &String) {}
fn copied(s: &mut String, choose: bool) {
    let r = &*s;
    let q = r;
    if choose {
        see(r);
        s.clear();
    } else {
        see(q);
        s.clear();
    }
}
"#,
        |d| {
            // The way into the `else` leaves at the `if`, not after `see(r)`.
            assert_eq!(past_the_body(d, "r", 5, 8).len(), 1);
            assert!(past_the_body(d, "r", 6, 8).is_empty());
        },
    );
}

#[test]
fn own_lane_into_the_second_operand() {
    inspect_turn(
        "second_operand",
        r#"fn ensure_nonempty(s: &mut String) -> bool {
    let r: &str = s.as_str();
    !r.is_empty() || {
        s.push_str("default");
        true
    }
}
"#,
        |d| {
            let (a, b) = (on_a_line(d, "s", 3), on_a_line(d, "s", 4));
            assert!(
                pieces(d, "s")
                    .iter()
                    .any(|(p, q, _)| (p.1 - a.1).abs() < 1. && (q.1 - b.1).abs() < 1.)
            );
            // Neither operand uses it later.
            assert!(!pieces(d, "s").iter().any(|(_, q, _)| q.1 > b.1 + 1.));
        },
    );
}

#[test]
fn own_lane_stops_where_every_path_gives_the_reference_a_new_value() {
    inspect_turn(
        "new_value_on_every_path",
        r#"fn show(s: String, t: String, u: String, a: bool, b: bool) {
    let mut r = &s;
    if a {
        if r.is_empty() {
            if b {
                r = &t;
            } else {
                r = &u;
            }
            println!("{}", r);
        } else {
        }
    } else {
    }
}
"#,
        |d| {
            let (used, new, read) = (on_a_line(d, "r", 4), on_a_line(d, "r", 6), on_a_line(d, "r", 10));
            let crosses = |y: f64| pieces(d, "r").iter()
                .any(|(p, q, _)| p.0 == new.0 && q.0 == new.0 && p.1.min(q.1) <= y && p.1.max(q.1) >= y);
            // The old borrow ends at the condition: s is free from there on.
            assert!(!crosses((used.1 + new.1) / 2.));
            assert!(crosses((new.1 + read.1) / 2.));
        },
    );
}

#[test]
fn own_lane_of_an_else_if_reaches_the_outer_join() {
    inspect_turn(
        "else_if_value",
        r#"fn main() {
    let f = String::from("x");
    let c = std::env::args().count() > 1;
    let tf = if c {
        String::new()
    } else if !c {
        println!("{}", f);
        f
    } else {
        String::new()
    };
    println!("{}", tf);
}
"#,
        |d| {
            let mut joins = d
                .descendants()
                .filter(|n| {
                    // (The outer one also receives the value.)
                    n.attribute("data-rv-id")
                        .is_some_and(|id| id.starts_with("tf@L11:dot:") && id.contains("branch_join"))
                })
                .map(continuation_point)
                .collect::<Vec<_>>();
            joins.sort_by(|a, b| a.0.total_cmp(&b.0));
            let &[outer, inner] = joins.as_slice() else {
                panic!("{joins:?}")
            };
            // Solid, as wherever an inner join hands on the value
            // (else_if_join_1294, `x` on L65).
            port_ink(d, inner, outer, false);
        },
    );
}

#[test]
fn own_lane_leaves_above_the_other_paths_end() {
    inspect_turn(
        "ends_into_the_else",
        r#"fn panics(o: Option<i32>, s: &mut String) {
    let m = &mut *s;
    let Some(x) = o else {
        println!("{}", s);
        panic!("none");
    };
    m.push_str(&x.to_string());
}
"#,
        |d| {
            // `m` ends at L3 only on the way into the `else`.
            let (ends, used) = (id_on(d, "m", 3), id_on(d, "m", 7));
            assert!(leads(d, &id_on(d, "m", 2), &used, &[&ends]));
            assert!(!leads(d, &ends, &used, &[]));
        },
    );
}

// Two `break`s give the loop's value. Before the second one leaves, the
// storage of `part` ends on the `let`'s last row: code of that way out, not
// of the code after the loop.
#[test]
fn own_lane_starts_where_the_lets_ways_meet() {
    for (name, last) in [("computed", "part + 1"), ("constant", "5")] {
        let src = format!(
            r#"fn next(n: &mut u32) -> Option<u32> {{ *n += 1; Some(*n) }}
fn main() {{
    let mut n = 0;
    let total = loop {{
        let Some(part) = next(&mut n) else {{
            break 0;
        }};
        if part == 1 {{
            continue;
        }}
        break {last};
    }};
    println!("{{total}}");
}}
"#
        );
        inspect_turn(name, &src, |d| {
            assert!(leads(d, &id_on(d, "total", 12), &id_on(d, "total", 13), &[]));
        });
    }
}

// The arm of `.await` that stores what the future gave has no rows.
#[test]
fn own_lane_goes_on_after_an_await() {
    for (name, call) in [("awaited", "take(s).await"), ("called", "s.len()")] {
        let src = format!(
            r#"async fn take(s: String) -> usize {{ s.len() }}

async fn run() -> usize {{
    let s = String::from("a");
    let n = {call};
    println!("got it");
    n
}}
"#
        );
        inspect_turn(name, &src, |d| {
            assert!(leads(d, &id_on(d, "n", 5), &id_on(d, "n", 7), &[]));
        });
    }
}

// A `match` on strings compares one pattern after the other. The reference
// is still read by the second test, so its line reaches that test.
#[test]
fn own_lane_between_two_tests_of_a_match() {
    inspect_turn(
        "two_tests",
        r#"fn plain(weather: &str, note: String) {
    match weather {
        "storm" => println!("stay"),
        "rain" => drop(note),
        "snow" => println!("ski"),
        _ => println!("walk"),
    }
}
"#,
        |d| {
            for (a, b) in [(3, 4), (4, 5)] {
                let [from, to] = [a, b].map(|row| {
                    let all = dots(d, "weather", row);
                    let trunk = dots(d, "weather", 1)[0].0;
                    *all.iter().find(|p| p.0 == trunk).unwrap()
                });
                assert!(
                    pieces(d, "weather")
                        .iter()
                        .any(|(p, q, _)| p.0 == from.0 && q.0 == to.0 && p.1 <= from.1 && q.1 >= to.1),
                    "weather L{a} to L{b}"
                );
            }
            // (No test reads the note: each way with it has a lane.)
            let fork = dots(d, "note", 3)[0];
            assert!(
                !pieces(d, "note")
                    .iter()
                    .any(|(p, q, _)| p.0 == fork.0 && q.0 == fork.0 && p.1 >= fork.1 && q.1 < dots(d, "note", 7)[0].1)
            );
        },
    );
    inspect_turn(
        "in_a_loop",
        r#"fn main() {
    let commands = ["add", "send"];
    for command in commands {
        match command {
            "add" => {
                println!("add");
                continue;
            }
            "send" => println!("send"),
            _ => println!("other"),
        }
        println!("done");
    }
}
"#,
        |d| {
            assert!(leads(d, &id_on(d, "command", 5), &id_on(d, "command", 9), &[]));
        },
    );
}

// One `break` gives the password away, the other doesn't. After the loop it
// is there or gone, from the loop's last row on.
#[test]
fn own_lane_from_the_end_of_a_loop() {
    inspect_turn(
        "after_the_loop",
        r#"fn main() {
    let password = String::from("open");
    let mut tries = 0;
    let opened = loop {
        if tries == 1 {
            break password;
        }
        tries += 1;
        if tries == 3 {
            break String::from("locked out");
        }
    };
    println!("{opened} after {tries}");
}
"#,
        |d| {
            assert!(leads(d, &id_on(d, "password", 12), &id_on(d, "password", 14), &[]));
        },
    );
}

// Every test that fails leads to the last arm. The part its pattern moves
// out leaves the rest on that arm's lane.
#[test]
fn own_lane_from_the_pattern_of_the_last_arm() {
    inspect_turn(
        "last_arm",
        r#"struct Order {
    item: String,
    note: Option<String>,
}

fn main() {
    let order = Order { item: String::from("soup"), note: Some(String::from("no salt")) };
    let line = match order {
        Order { item, note: Some(note) } if note.len() < 5 => format!("{item} ({note})"),
        Order { item, note: None } => item,
        Order { note, .. } => {
            println!("long note: {note:?}");
            String::from("ask the cook")
        }
    };
    println!("{line}");
}
"#,
        |d| {
            let pattern = dots(d, "order", 11)[0];
            assert!(pieces(d, "order").iter().any(|(p, q, state)| {
                *state == "full_privilege"
                    && (p.0 - pattern.0).abs() < 1.
                    && (p.1 - pattern.1).abs() < 5.
                    && q.0 == p.0
                    && q.1 > p.1 + 20.
            }));
        },
    );
}

// The `break` ends what is left of the pair. The other way still has it, on
// the same line.
#[test]
fn own_lane_goes_on_past_the_exit_of_a_partly_moved_pair() {
    inspect_turn(
        "partly_moved",
        r#"fn main() {
    let pairs = vec![(Some(String::from("sun")), 3), (None, 5)];
    let mut kept = Vec::new();
    for pair in pairs {
        let (Some(word), size) = pair else {
            println!("no word");
            continue;
        };
        if size == 0 {
            println!("drop {word}");
            break;
        }
        kept.push(word);
    }
    println!("{kept:?}");
}
"#,
        |d| {
            let exit = id_on(d, "pair", 11);
            assert!(leads(d, &id_on(d, "pair", 8), &id_on(d, "pair", 14), &[&exit]));
            assert!(leads(d, &id_on(d, "pair", 8), &exit, &[]));
        },
    );
}

// One line for every arm. Each test whose first arm is done with `r` gets a
// way around that arm to where the other one uses it.
#[test]
fn own_lane_around_each_arm_that_is_done_with_the_reference() {
    inspect_turn(
        "nested_ways",
        r#"fn read(_: &String) {}
fn run(m: &mut String, a: bool, b: bool) {
    let r = &*m;
    if a {
        if b {
            m.push('x');
        } else if a {
            let other = &mut *m;
        } else {
            read(r);
        }
    } else {
        let next = &*m;
    }
}
fn main() {}
"#,
        |d| {
            let pairs = pieces(d, "r");
            let (test, next, read) = (dots(d, "r", 5)[0], dots(d, "r", 7)[0], dots(d, "r", 10)[0]);
            for (from, to) in [(test, next), (next, read)] {
                // (Down beside the line from a dot of the first test.)
                assert!(
                    pairs.iter().any(|(p, q, _)| {
                        p.0 == q.0
                            && p.0 < from.0 - 5.
                            && p.1 >= from.1 - 15.
                            && p.1 <= from.1 + 25.
                            && q.1 <= to.1 + 1.
                            && q.1 > (from.1 + to.1) / 2.
                    }),
                    "{from:?} to {to:?}"
                );
            }
        },
    );
}

// Both arms leave on the test's own line: no path runs straight down.
#[test]
fn own_lane_has_no_line_past_two_breaks_on_one_row() {
    inspect_turn(
        "two_breaks",
        include_str!("../../../../rustviz-plugin/tests/loop_break_call_arg.rs"),
        |d| {
            for var in ["e", "f"] {
                let (test, end) = (dots(d, var, 31), dots(d, var, 32)[0]);
                assert!(!pieces(d, var).iter().any(|(p, q, _)| {
                    p.0 == end.0 && q.0 == end.0 && p.1 < end.1 - 2. && q.1 > end.1 - 2.
                }));
                // (Each way has its lane.)
                assert_eq!(test.len(), 3, "{var}");
            }
        },
    );
}
