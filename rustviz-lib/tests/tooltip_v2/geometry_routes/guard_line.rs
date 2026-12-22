//! When a guard fails, the next arm goes on from the guard. Every column
//! with a line on both arms shows it: the matched value, a variable the
//! guard reads, a reference that ends on the way.
use super::*;

/// A line leads from the guard's test, `lift` above the dot `from` when the
/// guard's borrow has a dot of its own there, to the dot `to`.
fn follows(d: &Document<'_>, from: &str, lift: f64, to: &str) {
    let (x, y) = decision_point(d, from);
    assert!(
        reaches(d, from, (x, y - lift), decision_point(d, to)),
        "no line for the failed guard from {from} to {to}"
    );
}

/// The same for a line that joins the next arm between two of its dots.
fn level(d: &Document<'_>, key: &str, from: Pos, to: Pos) -> bool {
    assert_eq!(from.1, to.1);
    reaches(d, key, from, to)
}

#[test]
fn guard_line_two_guards_on_none() {
    inspect_turn(
        "guard_line_two_guards_on_none",
        r#"fn parse(line: &str) -> usize {
    match line.split_once(' ') {
        Some(("add", text)) => text.len(),
        None if line == "undo" => 1,
        None if line == "quit" => 2,
        _ => 0,
    }
}

fn main() {
    println!("{}", parse("undo"));
}
"#,
        |d| {
            let quit = "line@L5:dot:static_lend+static_reacquire+hold_end";
            follows(
                d,
                "line@L4:dot:static_lend+static_reacquire+hold_end",
                0.,
                quit,
            );
            follows(d, quit, 0., "line@L5:dot:hold_end+static_reacquire");
            // The arms' own dots say where the reference ends. Between the
            // lanes there is no line for another one.
            assert!(!d
                .descendants()
                .any(|n| n.attribute("data-rv-id") == Some("line@L5:dot:ref_last_use")));
        },
    );
}

#[test]
fn guard_line_reference_unused_by_the_guard() {
    inspect_turn(
        "guard_line_reference_unused_by_the_guard",
        r#"#[derive(Debug)]
struct Window {
    title: String,
    width: u32,
}

fn parse_width(text: &str) -> Result<u32, String> {
    match text.parse() {
        Ok(n) if n > 0 => Ok(n),
        Ok(_) => Err(String::from("width is zero")),
        Err(error) => Err(format!("{text}: {error}")),
    }
}

fn window(name: &str, size: &str) -> Result<Window, String> {
    let title = format!("{name} - editor");
    let width = parse_width(size)?;
    Ok(Window { title, width })
}

fn main() {
    let good = window("notes", "80");
    let bad = window("notes", "wide");
    println!("{good:?}");
    if let Err(reason) = bad {
        println!("{reason}");
    }
}
"#,
        |d| follows(d, "text@L9:dot:hold_end", 0., "text@L9:dot:hold_end#2"),
    );
}

#[test]
fn guard_line_mutable_reference() {
    inspect_turn(
        "guard_line_mutable_reference",
        r#"struct Kettle {
    water: Option<u32>,
}

impl Kettle {
    fn pour(&mut self) -> u32 {
        match &mut self.water {
            Some(level) if *level > 1 => {
                *level -= 1;
                1
            }
            Some(_) => {
                self.water = None;
                1
            }
            None => 0,
        }
    }
}

fn main() {
    let mut kettle = Kettle { water: Some(2) };
    println!("{} {}", kettle.pour(), kettle.pour());
    println!("{:?}", kettle.water);
}
"#,
        |d| {
            follows(
                d,
                "self@L8:dot:hold_end",
                0.,
                "self@L13:dot:hold_end+write_through_ref",
            )
        },
    );
}

#[test]
fn guard_line_copied_payload_in_a_loop() {
    inspect_turn(
        "guard_line_copied_payload_in_a_loop",
        r#"struct Offer {
    shop: String,
    price: u32,
}

fn cheapest(offers: &[Offer]) -> Option<&Offer> {
    let mut best: Option<&Offer> = None;
    for offer in offers {
        match best {
            Some(b) if b.price <= offer.price => {}
            _ => best = Some(offer),
        }
    }
    best
}

fn main() {
    let mut offers = vec![Offer { shop: String::from("north"), price: 9 }];
    offers.push(Offer { shop: String::from("south"), price: 7 });
    let Some(best) = cheapest(&offers) else {
        return;
    };
    println!("{} for {}", best.shop, best.price);
    offers[1].price += 5;
    println!("{}", offers[1].price);
}
"#,
        |d| {
            let copy = "best@b6_p0@L10:dot:static_reacquire+duplicate";
            follows(d, copy, 12., "best@b6_p0@L10:dot:static_reacquire");
        },
    );
}

#[test]
fn guard_line_beside_an_older_loan() {
    inspect_turn(
        "guard_line_beside_an_older_loan",
        r#"fn main() {
    let prices = [5, 7, 6, 6, 9, 2];
    let mut falls = [false; 5];
    let mut deepest: Option<&[i32]> = None;
    for (day, pair) in prices.windows(2).enumerate() {
        falls[day] = pair[1] < pair[0];
        if !falls[day] {
            continue;
        }
        deepest = match deepest {
            Some(old) if old[0] - old[1] >= pair[0] - pair[1] => Some(old),
            _ => Some(pair),
        };
    }
    if let Some([from, to]) = deepest {
        println!("from {from} to {to}");
    }
    println!("{falls:?}");
}
"#,
        |d| {
            let copy = "deepest@L11:dot:static_reacquire+duplicate+borrow_end";
            // The release also ends a loan from an earlier turn, on every way
            // into the arm: it stays on the arm's line.
            let release = "deepest@L11:dot:loan_end+static_reacquire";
            let (from, to) = (decision_point(d, copy), decision_point(d, release));
            assert!(level(d, copy, (from.0, from.1 - 12.), (to.0, from.1 - 12.)));
            assert_eq!(from.1, to.1);
        },
    );
}

#[test]
fn guard_line_chain_of_copies() {
    inspect_turn(
        "guard_line_chain_of_copies",
        r#"fn main() {
    let scores = [Some(4), Some(11), None, Some(70)];
    let mut total = 0;
    for score in scores {
        let points = match score {
            Some(p) if p < 5 => continue,
            Some(p) if p > 50 => 50,
            Some(p) => p,
            None => continue,
        };
        total += points;
    }
    println!("{total}");
}
"#,
        |d| {
            let second = "score@L7:dot:static_reacquire+duplicate";
            follows(
                d,
                "score@L6:dot:static_lend+static_reacquire+duplicate",
                0.,
                second,
            );
            follows(d, second, 12., "score@L7:dot:static_reacquire");
        },
    );
}

#[test]
fn guard_line_after_a_plain_arm() {
    inspect_turn(
        "guard_line_after_a_plain_arm",
        r#"fn pick(slot: Option<String>, loud: bool) -> String {
    match slot {
        None => String::from("-"),
        Some(s) if loud => s.to_uppercase(),
        Some(s) => s,
    }
}
fn main() { println!("{}", pick(Some(String::from("hi")), false)); }
"#,
        |d| {
            follows(
                d,
                "slot@L4:dot:move+static_reacquire",
                0.,
                "slot@L5:dot:move",
            )
        },
    );
}

#[test]
fn guard_line_array_elements() {
    inspect_turn(
        "guard_line_array_elements",
        r#"fn main() {
    let names = [String::from("ann"), String::from("bob")];
    let limit = 3;
    let first = match names {
        [a, b] if limit > 2 => a + &b,
        [_, b] => b,
    };
    println!("{first}");
}
"#,
        |d| {
            fork(
                d,
                "names@L5:dot:static_lend+static_reacquire+move",
                "names@L5:dot:static_reacquire",
                "names>b@L5:arrow:move",
            )
        },
    );
}

#[test]
fn guard_line_break_with_value() {
    inspect_turn(
        "guard_line_break_with_value",
        r#"fn main() {
    let secret = String::from("b");
    let tries = [Some("a"), None, Some("b")];
    let mut i = 0;
    let hit = loop {
        match tries[i] {
            Some(t) if t == secret => break secret,
            _ => i += 1,
        }
        if i == 3 { break String::new(); }
    };
    println!("{hit}");
}
"#,
        |d| {
            for (name, next) in [("secret", 120.), ("tries", 0.)] {
                let kind = if name == "secret" {
                    "move"
                } else {
                    "duplicate"
                };
                let test = format!("{name}@L7:dot:static_lend+static_reacquire+{kind}+break_jump");
                let from = decision_point(d, &test);
                let to = if name == "secret" {
                    (next, from.1)
                } else {
                    decision_point(d, "tries@L7:dot:conditional_release")
                };
                assert!(
                    level(d, &test, from, to),
                    "{name}: no line for the failed guard"
                );
            }
        },
    );
}

#[test]
fn guard_line_outer_variable_moved_by_the_arm() {
    inspect_turn(
        "guard_line_outer_variable_moved_by_the_arm",
        r#"fn main() {
    let key = String::from("open");
    let word = Some("shut");
    let found = match word {
        Some(w) if w == key => key,
        Some(w) => String::from(w),
        None => String::new(),
    };
    println!("{found}");
}
"#,
        |d| {
            follows(
                d,
                "key@L5:dot:static_lend+static_reacquire+move",
                0.,
                "key@L6:dot:guard_fail",
            )
        },
    );
}

#[test]
fn guard_line_three_tests() {
    inspect_turn(
        "guard_line_three_tests",
        r#"fn grade(work: Option<String>) -> String {
    match work {
        Some(w) if w.len() > 9 => w,
        Some(w) if w.is_empty() => String::from("empty"),
        Some(w) if w.starts_with('x') => w + "!",
        Some(w) => format!("({w})"),
        None => String::from("none"),
    }
}
fn main() { println!("{}", grade(Some(String::from("xyz")))); }
"#,
        |d| {
            let test = |row| format!("work@L{row}:dot:static_lend+static_reacquire+move");
            follows(d, &test(3), 0., &test(4));
            follows(d, &test(4), 0., &test(5));
            follows(d, &test(5), 0., "work@L6:dot:move");
        },
    );
}

#[test]
fn guard_line_not_for_a_finished_reference() {
    inspect_turn(
        "guard_line_not_for_a_finished_reference",
        r#"enum Door {
    Open,
    Locked(String),
    Broken,
}

struct House {
    door: Door,
}

impl House {
    fn unlock(&mut self, key: &str) {
        self.door = match std::mem::replace(&mut self.door, Door::Broken) {
            Door::Locked(code) if code == key => Door::Open,
            other => other,
        };
    }
}

fn main() {
    let mut house = House { door: Door::Locked(String::from("42")) };
    house.unlock("42");
    println!("{}", matches!(house.door, Door::Open));
}
"#,
        |d| {
            // `key` is done when the comparison returns, before the test.
            let test = "key@L14:dot:static_lend+static_reacquire+hold_end";
            let (from, to) = (
                decision_point(d, test),
                decision_point(d, "key@L14:dot:hold_end"),
            );
            assert!(!reaches(d, test, from, to));
        },
    );
}
