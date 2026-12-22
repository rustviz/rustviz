//! A failed guard doesn't always lead to the next arm. These are the other
//! ways on: past an arm that can't match any more, to several arms, out of
//! an arm written wholly by a macro, for a value without a name.
use super::*;

/// The lines of the variable that `key` is a dot of, both sides of a hollow one.
fn sides(d: &Document<'_>, key: &str) -> Vec<(Pos, Pos)> {
    let hash = port_id(d, key).attribute("data-hash").unwrap();
    d.descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash))
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect()
}

/// A level line from `from` to `to` that passes the lane at `over` in an arc.
fn hops(d: &Document<'_>, key: &str, from: Pos, to: Pos, over: f64) {
    let y = from.1;
    assert!(from.0 < over && over < to.0);
    assert!(
        reaches(d, key, from, (over - 9., y)),
        "no line up to the arc"
    );
    assert!(
        reaches(d, key, (over + 9., y), to),
        "no line from the arc on"
    );
    let all = sides(d, key);
    assert!(
        all.iter()
            .any(|&(a, b)| dist(a, (over, y - 9.)) < 3. || dist(b, (over, y - 9.)) < 3.),
        "no arc over the lane between"
    );
    assert!(
        !all.iter().any(|&(a, b)| {
            (a.1 - b.1).abs() < 0.1 && (a.1 - y).abs() < 3. && a.0 < over - 4. && over + 4. < b.0
        }),
        "a line runs straight through the lane between"
    );
}

#[test]
fn guard_rest_past_an_arm_that_cannot_match() {
    inspect_turn(
        "guard_rest_past_an_arm_that_cannot_match",
        r#"enum Message {
    Text(String),
    Pair(String, u32),
}

fn send(packet: Message) -> usize {
    match packet {
        Message::Text(item) if !item.is_empty() => item.len(),
        Message::Pair(item, _) => item.len() + 1,
        _ => 0,
    }
}

fn main() {
    println!("{}", send(Message::Text(String::new())));
}
"#,
        |d| {
            let guard = "packet@L8:dot:static_lend+static_reacquire+move";
            let release = decision_point(d, "packet@L8:dot:static_reacquire");
            let between = decision_point(d, "packet@L9:dot:move").0;
            hops(d, guard, decision_point(d, guard), release, between);
        },
    );
}

#[test]
fn guard_rest_arm_written_by_a_macro() {
    inspect_turn(
        "guard_rest_arm_written_by_a_macro",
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
            for (field, last) in [("order.item", "order.item@L10"), ("order.note", "")] {
                let guard = format!("{field}@L9:dot:static_lend+static_reacquire+move");
                let from = decision_point(d, &guard);
                let to = decision_point(d, &format!("{field}@L9:dot:static_reacquire"));
                hops(d, &guard, from, to, (from.0 + to.0) / 2.);
                if !last.is_empty() {
                    assert_eq!(
                        decision_point(d, &format!("{last}:dot:move")).0,
                        (from.0 + to.0) / 2.
                    );
                }
            }
            // The whole value has no borrow of its own, but the same ways on.
            let guard = "order@L9:dot:move";
            let from = decision_point(d, guard);
            let third = decision_point(d, "order@L11:dot:move").0;
            let between = decision_point(d, "order@L10:dot:move").0;
            hops(d, guard, from, (third, from.1), between);
        },
    );
}

#[test]
fn guard_rest_two_arms_can_follow() {
    inspect_turn(
        "guard_rest_two_arms_can_follow",
        r#"enum Score {
    Points(u32, String),
    Forfeit,
}

fn classify(score: Score, bonus: bool) -> String {
    match score {
        Score::Points(p, tag) if bonus && p >= 50 => tag,
        Score::Points(50..=100, tag) => tag,
        Score::Points(_, tag) => tag,
        Score::Forfeit => String::from("none"),
    }
}

fn main() {
    println!("{}", classify(Score::Points(60, String::from("pass")), false));
}
"#,
        |d| {
            let guard = "score@L8:dot:static_lend+move+static_reacquire+duplicate";
            let from = decision_point(d, guard);
            let fork = decision_point(d, "score@L7:dot:branch");
            for arm in ["score@L9:dot:move", "score@L10:dot:move+branch_join"] {
                let to = decision_point(d, arm);
                assert!(reaches(d, guard, from, to), "no line to {arm}");
                // The compiler has no other way into these two.
                assert!(!sides(d, guard).iter().any(|&(a, b)| {
                    dist(a, fork) < 4. && (b.0 - to.0).abs() < 4. && b.1 < from.1
                }));
            }
        },
    );
}

#[test]
fn guard_rest_argument_leaves_from_the_guard() {
    inspect_turn(
        "guard_rest_argument_leaves_from_the_guard",
        r#"fn even(n: i32) -> bool {
    n % 2 == 0
}

fn half(count: Option<i32>) -> i32 {
    match count {
        Some(n) if even(n) => n / 2,
        _ => 0,
    }
}

fn main() {
    println!("{}", half(Some(4)));
}
"#,
        |d| {
            let commit = decision_point(d, "count@L7:dot:static_reacquire+duplicate");
            let from = shaft(d, "count>even@L7:arrow:copy");
            assert!(
                dist(from, (commit.0, commit.1 - 12.)) < 8.,
                "the argument's arrow starts at {from:?}, beside the guard"
            );
        },
    );
}

#[test]
fn guard_rest_temporary() {
    inspect_turn(
        "guard_rest_temporary",
        r#"fn name() -> Option<String> {
    Some(String::from("Ada"))
}

fn main() {
    match name() {
        Some(n) if n.len() > 3 => println!("{n}"),
        _ => {}
    }
}
"#,
        |d| {
            let commit = "(temporary)@L7:dot:move";
            let (x, y) = decision_point(d, commit);
            let fork = decision_point(d, "(temporary)@L6:dot:acquire+branch");
            assert!(reaches(d, commit, (x, y - 12.), (2. * fork.0 - x, y - 12.)));
        },
    );
}

#[test]
fn guard_rest_not_for_a_value_the_guard_takes() {
    inspect_turn(
        "guard_rest_not_for_a_value_the_guard_takes",
        r#"fn long(text: String) -> bool {
    text.len() > 9
}

fn main() {
    let mut text = String::from("draft");
    let kind = Some(5);
    match kind {
        Some(_) if long(text) => println!("long"),
        _ => {
            text = String::from("new");
            println!("{text}");
        }
    }
}
"#,
        |d| {
            let taken = "text@b4_p1@L9:dot:move";
            let from = decision_point(d, taken);
            let to = decision_point(d, "text@b4_p1@L10:dot:branch_join");
            assert!(!reaches(d, taken, from, (to.0, from.1)));
            // The way on is dashed: the value is gone.
            assert!(d.descendants().any(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-rv-exit-stub").is_some()
                    && dist((coord(n, "x1"), coord(n, "y1")), from) < 1.
                    && n.attribute("style")
                        .is_some_and(|s| s.contains("dasharray: 4 4"))
            }));
        },
    );
}

#[test]
fn guard_rest_not_from_the_body_of_the_arm() {
    inspect_turn(
        "guard_rest_not_from_the_body_of_the_arm",
        r#"fn close(n: i32, log: String) {
    match n {
        x if x > 3 => {
            drop(log);
        }
        _ => println!("{n}"),
    }
}

fn main() {
    close(2, String::from("log"));
}
"#,
        |d| {
            let dropped = "log@L4:dot:move";
            let (x, y) = decision_point(d, dropped);
            let fork = decision_point(d, "log@L3:dot:branch");
            for lift in [0., 12.] {
                assert!(!reaches(
                    d,
                    dropped,
                    (x, y - lift),
                    (2. * fork.0 - x, y - lift)
                ));
            }
        },
    );
}

#[test]
fn guard_rest_a_guard_over_several_lines_fails_once() {
    inspect_turn(
        "guard_rest_a_guard_over_several_lines_fails_once",
        r#"fn long(text: &String) {
    println!("{text}");
}

fn pick(name: Option<String>, all: bool) -> usize {
    match name {
        Some(n) if {
            long(&n);
            all
        } => n.len(),
        _ => 0,
    }
}

fn main() {
    println!("{}", pick(Some(String::from("Ada")), false));
}
"#,
        |d| {
            let commit = "name@L10:dot:static_reacquire+move";
            let x = decision_point(d, commit).0;
            let mut heights: Vec<_> = sides(d, commit)
                .into_iter()
                .filter(|&(a, b)| (a.1 - b.1).abs() < 0.1 && (a.0 - x).abs() < 4. && b.0 > x + 8.)
                .map(|(a, _)| (a.1 / 5.).round() as i64)
                .collect();
            heights.sort_unstable();
            heights.dedup();
            assert_eq!(heights.len(), 1, "lines at {heights:?}");
        },
    );
}

#[test]
fn guard_rest_borrow_that_ends_on_a_row_of_its_own() {
    inspect_turn(
        "guard_rest_borrow_that_ends_on_a_row_of_its_own",
        r#"enum Shape {
    Round(u8),
    Flat(u8),
}

fn main() {
    let mut turns = 0;
    let shape = Shape::Flat(3);
    match shape {
        Shape::Round(n) | Shape::Flat(n) if {
            turns += 1;
            n > 1
        } => println!("{n}"),
        _ => {}
    }
    println!("{turns}");
}
"#,
        |d| {
            let commit = "shape@L13:dot:static_reacquire+duplicate";
            let release = decision_point(d, "shape@L12:dot:conditional_release");
            let x = decision_point(d, commit).0;
            assert!(reaches(d, commit, (x, release.1), release));
        },
    );
}

#[test]
fn guard_rest_if_let_in_the_guard() {
    inspect_turn(
        "guard_rest_if_let_in_the_guard",
        r#"fn lookup(id: u32) -> Option<String> {
    Some(id.to_string())
}
fn main() {
    let request = Some(1);
    let reply = match request {
        Some(id) if let Some(name) = lookup(id) => name,
        Some(id) => format!("no user {id}"),
        None => String::from("no request"),
    };
    println!("{reply}");
}
"#,
        |d| {
            let guard = "request@L7:dot:static_reacquire+duplicate";
            let to = decision_point(d, "request@L7:dot:static_reacquire");
            assert!(reaches(d, guard, decision_point(d, guard), to));
        },
    );
}

#[test]
fn guard_rest_after_an_earlier_guard() {
    inspect_turn(
        "guard_rest_after_an_earlier_guard",
        r#"fn main() {
    let password = Some(String::from("hunter2"));
    let attempts = 2;
    match password {
        Some(word) if word.len() < 8 => println!("{word} is too short"),
        Some(word) if attempts > 3 => println!("locked with {word}"),
        Some(word) => {
            let saved = word;
            println!("saved {saved}");
        }
        None => println!("no password"),
    }
    println!("{attempts} attempts");
}
"#,
        |d| {
            // The first guard's failure leads to the second one's lane.
            let guard = "password@L6:dot:move+static_reacquire";
            let (x, y) = decision_point(d, guard);
            let to = decision_point(d, "password@L6:dot:static_reacquire");
            assert!(reaches(d, guard, (x, y - 12.), (to.0, y - 12.)));
        },
    );
}

#[test]
fn guard_rest_borrow_from_before_the_match() {
    inspect_turn(
        "guard_rest_borrow_from_before_the_match",
        r#"fn main() {
    let words = ["pear", "fig", "apple"];
    let mut shortest: Option<String> = None;
    for word in words {
        match &shortest {
            Some(best) if best.len() <= word.len() => println!("keep {best}"),
            Some(_) => shortest = Some(word.to_string()),
            None => shortest = Some(word.to_string()),
        }
    }
    println!("{shortest:?}");
}
"#,
        |d| {
            let arm = "shortest@L6:dot:conditional_release";
            let (x, y) = decision_point(d, arm);
            let to = decision_point(d, "shortest@L6:dot:static_reacquire");
            assert!(reaches(d, arm, (x, y - 12.), to));
        },
    );
}

#[test]
fn guard_rest_beside_a_borrow_arrow() {
    inspect_turn(
        "guard_rest_beside_a_borrow_arrow",
        r#"struct Node {
    key: i32,
}
fn place(root: &mut Option<Node>, key: i32) -> i32 {
    match root {
        None => {
            *root = Some(Node { key });
            0
        }
        Some(node) if key == node.key => 1,
        Some(node) if key < node.key => key + 2,
        Some(_) => key + 3,
    }
}
fn main() {
    println!("{}", place(&mut None, 4));
}
"#,
        |d| {
            let first = "root@L10:dot:mutable_lend+mutable_reacquire+hold_end";
            let second = "root@L11:dot:mutable_lend+mutable_reacquire+hold_end";
            for (from, to) in [(first, second), (second, "root@L11:dot:hold_end")] {
                let (x, y) = decision_point(d, from);
                assert!(
                    reaches(d, from, (x, y - 12.), decision_point(d, to)),
                    "no line from {from} to {to}"
                );
            }
        },
    );
}
