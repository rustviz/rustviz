//! A side of a branch that leaves early (`return`, `break`, `?`,
//! `continue`): the other side's line goes on, in its own state.
use super::{
    break_track::{dots, pieces},
    *,
};

/// The rows' places on the page, by any dot on them.
fn row_y(d: &Document<'_>, row: usize) -> f64 {
    let row = row.to_string();
    d.descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("dot") && n.attribute("data-rv-line") == Some(&row)
        })
        .find_map(|n| n.descendants().find(|c| c.has_tag_name("circle")))
        .map(|c| coord(c, "cy"))
        .unwrap()
}

/// The strokes that pass a height: where, and in which state.
fn passing<'a>(d: &'a Document<'_>, var: &str, y: f64) -> Vec<(f64, &'a str)> {
    // (A solid line of the column itself is one `line`.)
    let own = d.descendants().filter(|n| {
        n.has_tag_name("line")
            && n.attribute("data-rv-var") == Some(var)
            && n.attribute("data-rv-kind") == Some("line")
    });
    pieces(d, var)
        .into_iter()
        .filter(|(p, q, _)| p.0 == q.0 && p.1 < y && y < q.1)
        .map(|(p, _, state)| (p.0, state))
        .chain(
            own.filter(|n| coord(*n, "y1") < y && y < coord(*n, "y2"))
                .map(|n| (coord(n, "x1"), n.attribute("data-rv-state").unwrap())),
        )
        .collect()
}

#[test]
fn leaving_side_of_an_if_after_a_question_mark() {
    inspect_turn(
        "question_then_break",
        r#"fn read(text: &str) -> Option<i32> {
    text.parse().ok()
}
fn total(texts: &[&str]) -> Option<Vec<i32>> {
    let mut seen = Vec::new();
    for text in texts {
        let n = read(text)?;
        if n == 0 {
            break;
        }
        seen.push(n);
    }
    Some(seen)
}
fn main() {
    println!("{:?}", total(&["1", "0"]));
}
"#,
        |d| {
            // The pass that goes on has its line, on the lane of the test.
            let push = dots(d, "seen", 11)[0];
            for y in [push.1 - 25., push.1 - 5., push.1 + 5.] {
                assert!(
                    passing(d, "seen", y)
                        .iter()
                        .any(|(x, s)| *x == push.0 && !s.contains("gray")),
                    "{y}"
                );
            }
        },
    );
}

const HERO: &str = r#"struct Hero {
    health: u32,
    bag: Vec<String>,
}
fn main() {
    let mut hero = Hero { health: 4, bag: Vec::new() };
    let health = &mut hero.health;
    if *health > 9 {
        *health = 9;
        println!("{}", hero.bag.len());
        LEAVE
    }
    *health += 3;
    println!("{} {}", hero.health, hero.bag.len());
}
"#;

#[test]
fn leaving_side_ends_a_fields_borrow() {
    inspect_turn("group_return", &HERO.replace("LEAVE", "return;"), |d| {
        let line = dots(d, "hero", 6)[0].0;
        // Two ways past the `if`: free again where it returns, borrowed on
        // the way that goes on.
        let y = row_y(d, 10) + 8.;
        let ways = passing(d, "hero", y);
        assert_eq!(ways.len(), 2, "{ways:?}");
        assert!(ways.iter().all(|(x, _)| *x != line), "{ways:?}");
        assert!(ways[0].0.min(ways[1].0) < line && ways[0].0.max(ways[1].0) > line);
        let left = if ways[0].0 < ways[1].0 { ways[0] } else { ways[1] };
        assert_eq!(left.1, "full_privilege");
    });
}

#[test]
fn leaving_side_joins_where_neither_leaves_control() {
    inspect_turn("group_go_on", &HERO.replace("LEAVE", ""), |d| {
        let line = dots(d, "hero", 6)[0].0;
        let ways = passing(d, "hero", row_y(d, 10) + 8.);
        assert_eq!(ways.len(), 2, "{ways:?}");
        assert!(ways.iter().all(|(x, _)| *x != line), "{ways:?}");
    });
}

const SHARED: &str = r#"fn main() {
    let mut count = 4;
    let health = &count;
    let mut tries = 0;
    loop {
        if *health > 3 {
            println!("fit");
            break;
        }
        tries += *health;
    }
    count += tries;
    println!("{count}");
}
"#;

#[test]
fn leaving_side_free_from_its_first_row() {
    // The borrow ends on the way into the arm: the pass that stays holds it.
    inspect_turn("shared_break", SHARED, |d| {
        let line = dots(d, "count", 2)[0].0;
        let ways = passing(d, "count", row_y(d, 8) - 10.);
        assert!(
            ways.iter()
                .any(|(x, s)| *x < line && s.starts_with("full_privilege")),
            "{ways:?}"
        );
        assert!(
            ways.iter()
                .any(|(x, s)| *x > line && s.starts_with("partial_privilege")),
            "{ways:?}"
        );
        // No gap above the row the pass goes on from.
        assert!(!passing(d, "count", row_y(d, 10)).is_empty());
    });
}

#[test]
fn leaving_side_carries_the_value_it_was_given() {
    inspect_turn(
        "value_at_a_break",
        r#"fn main() {
    let guesses = [3, 9, 7];
    let mut tries = 0;
    let verdict;
    loop {
        if tries == guesses.len() {
            verdict = String::from("gave up");
            break;
        }
        tries += 1;
        if guesses[tries - 1] == 7 {
            verdict = String::from("got it");
            break;
        }
    }
    println!("{verdict} after {tries}");
}
"#,
        |d| {
            let (first, second) = (dots(d, "verdict", 7)[0], dots(d, "verdict", 12)[0]);
            assert_eq!(first.0, second.0);
            // The first `break`'s way runs beside the code it skips.
            for row in [10, 11] {
                let ways = passing(d, "verdict", row_y(d, row));
                assert_eq!(ways.len(), 1, "{row}: {ways:?}");
                assert_ne!(ways[0].0, first.0);
            }
        },
    );
}

#[test]
fn leaving_side_of_a_let_else_reaches_no_join() {
    inspect_turn(
        "let_else_continue",
        r#"fn main() {
    let words = vec!["bee", ""];
    let mut firsts = String::new();
    for word in &words {
        let Some(first) = word.chars().next() else {
            continue;
        };
        firsts.push(first);
        firsts.push_str(word);
    }
    println!("{firsts}");
}
"#,
        |d| {
            // `word` isn't used in the `else`: no lane of it comes back
            // from the `continue`.
            let line = dots(d, "word", 4)[0].0;
            let back = pieces(d, "word")
                .into_iter()
                .filter(|(p, q, _)| p.0 != q.0 && q.0 == line && p.0 < line)
                .count();
            assert_eq!(back, 0);
        },
    );
}

#[test]
fn leaving_side_of_an_if_on_the_question_marks_lane() {
    inspect_turn(
        "question_then_if",
        r#"fn price(name: &str) -> Option<usize> {
    name.find('a')
}
fn shop(names: &[&str]) -> Option<Vec<String>> {
    let mut cart = Vec::new();
    for name in names {
        let cost = price(name)?;
        if cost > 5 {
            break;
        }
        cart.push(name.to_string());
    }
    Some(cart)
}
fn main() {
    println!("{:?}", shop(&["pear", "apple"]));
}
"#,
        |d| {
            // The `if` below the `?` divides the lane the `?` goes on in.
            let (test, used) = (dots(d, "name", 8)[0], dots(d, "name", 11)[0]);
            let join = dots(d, "name", 10)[0];
            assert_eq!(test.0, join.0);
            assert_eq!(join.0, used.0);
            for y in [(test.1 + join.1) / 2., (join.1 + used.1) / 2.] {
                assert!(!passing(d, "name", y).is_empty(), "{y}");
            }
            // No other mark of it floats beside that lane on the test's row.
            assert_eq!(dots(d, "name", 8).len(), 1);
        },
    );
}
