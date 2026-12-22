//! A dashed lane goes beside rows its path does not run. Its dashes still say
//! whether the place can be changed on that path: thick ones for "yes", two
//! thin ones for "only read".
use super::line_styles::{draw, styles};
use roxmltree::Document;

/// The looks of the dashed lines of `var`'s lane beside row `row`.
fn dashes(d: &Document<'_>, var: &str, row: usize) -> Vec<String> {
    let hash = d
        .descendants()
        .find(|n| n.attribute("data-rv-var") == Some(var) && n.has_attribute("data-hash"))
        .and_then(|n| n.attribute("data-hash"))
        .unwrap_or_else(|| panic!("no column {var}"));
    let y = 35. + 30. * row as f64 + 17.;
    let mut looks = d
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash))
        .filter(|n| n.attribute("style").is_some_and(|s| s.contains("stroke-dasharray: 4 4") && !s.contains("transparent")))
        .filter(|n| {
            let at = |key| n.attribute(key).unwrap().parse::<f64>().unwrap();
            at("x1") == at("x2") && at("y1") <= y && y <= at("y2")
        })
        .map(|n| n.attribute("class").unwrap_or("").split(' ').next().unwrap().to_owned())
        .collect::<Vec<_>>();
    looks.dedup();
    looks
}

// After the test fails nothing happens to `numbers`: it can still be changed.
#[test]
fn the_way_past_code_keeps_a_mutable_reference_changeable() {
    draw(
        "grey_while",
        r#"fn shrink(numbers: &mut Vec<i32>, limit: usize) {
    while numbers.len() > limit {
        if numbers[0] < 0 {
            numbers.remove(0);
        } else {
            numbers.pop();
        }
    }
    numbers.push(0);
}
"#,
        |d| assert_eq!(dashes(d, "numbers", 3), ["solid"]),
    );
    draw(
        "grey_if",
        r#"struct Shelf {
    books: Vec<u32>,
}

fn tidy(shelf: &mut Shelf, full: bool) {
    if full {
        shelf.books.clear();
        println!("empty");
    }
    shelf.books.push(1);
}
"#,
        |d| assert_eq!(dashes(d, "shelf", 7), ["solid"]),
    );
}

// The way into `else`: `get_mut` found nothing, so nothing holds its borrow.
#[test]
fn a_borrow_that_found_nothing_leaves_the_reference_changeable() {
    draw(
        "grey_if_let",
        r#"use std::collections::HashMap;

fn count_word(counts: &mut HashMap<String, u32>, word: &str) {
    if let Some(count) = counts.get_mut(word) {
        *count += 1;
    } else {
        println!("new");
        counts.insert(word.to_string(), 1);
    }
}
"#,
        |d| assert_eq!(dashes(d, "counts", 5), ["solid"]),
    );
}

// On the way into `None` `items` is still needed: `order` can only be read.
// Past the arm of `Some`, which used `items` last, it can be changed.
#[test]
fn a_shared_borrow_shows_on_the_way_in_and_not_on_the_way_out() {
    draw(
        "grey_shared",
        r#"struct Order {
    items: Vec<String>,
    paid: bool,
}

fn check(order: &mut Order) {
    let items = &order.items;
    match items.first() {
        Some(item) => {
            println!("first {item}");
            println!("{}", items.len());
        }
        None => {
            println!("empty");
            println!("{}", items.len());
        }
    }
    order.paid = true;
}
"#,
        |d| {
            for row in [9, 10] {
                assert_eq!(styles(d, "order", row, 17.)[0], "hollow", "below L{row}");
            }
            assert_eq!(dashes(d, "order", 10), ["hollow"]);
            assert_eq!(dashes(d, "order", 14), ["solid"]);
        },
    );
}
