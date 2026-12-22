//! A stored borrow forbids a use of its holder, or of its lender, however
//! it was stored. The line has to say so from the row on where rustc does.
use super::line_styles::{draw, expect, styles};

// Two pushes, one in an `if` and one in a loop: neither is the reason on
// its own. After the move of `queue` a read of `done` is E0505.
fn filled(last: &str) -> String {
    format!(
        r#"fn main() {{
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut other = vec![String::from("iron")];
    let mut done = Vec::new();
    let mut tasks = queue.iter();
    if let Some(first) = tasks.next() {{
        done.push(first);
    }}
    for task in tasks {{
        done.push(task);
    }}
    println!("{{done:?}}");
    {last};
    println!("-");
}}
"#
    )
}

#[test]
fn a_vector_filled_on_several_paths_ends_with_its_lender() {
    expect(
        "held_filled_moved",
        &filled("let archive = queue"),
        "done",
        &[(11, "solid"), (12, "solid"), (13, "dashed"), (14, "dashed")],
    );
}

#[test]
fn a_vector_filled_on_several_paths_outlives_other_moves() {
    expect(
        "held_filled_other",
        &filled("other.push(String::new())"),
        "done",
        &[(11, "solid"), (12, "solid"), (13, "solid"), (14, "solid")],
    );
}

// A new value holds nothing of the old lender: rustc accepts a read again.
#[test]
fn a_new_value_makes_the_holder_usable_again() {
    draw(
        "held_filled_again",
        r#"fn main() {
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut done = Vec::new();
    for task in queue.iter() {
        done.push(task.as_str());
    }
    println!("{done:?}");
    let archive = queue;
    println!("{}", archive.len());
    done = vec!["none"];
    println!("{done:?}");
}
"#,
        |d| {
            assert_eq!(styles(d, "done", 7, 17.), ["solid"]);
            assert_eq!(styles(d, "done", 8, 17.), ["dashed"]);
            assert_eq!(styles(d, "done", 9, 17.), ["dashed"]);
            assert_eq!(styles(d, "done", 10, 17.), ["solid"]);
        },
    );
}

// `retain` calls the closure while it borrows `prices` mutably. Between
// the brackets of an ordinary argument `prices` can still be read.
#[test]
fn a_receiver_is_lent_inside_the_calls_closure() {
    draw(
        "held_retain",
        r#"fn main() {
    let limit = 10;
    let mut prices = vec![4, 12];
    prices.retain(|price| {
        *price < limit
    });
    println!("{prices:?}");
}
"#,
        |d| {
            assert_eq!(styles(d, "prices", 3, 17.), ["solid"]);
            assert_eq!(styles(d, "prices", 4, 17.), ["lent"]);
            assert_eq!(styles(d, "prices", 5, 17.), ["lent"]);
            assert_eq!(styles(d, "prices", 6, 17.), ["solid"]);
        },
    );
    draw(
        "held_retain_map",
        r#"use std::collections::HashMap;

fn main() {
    let mut stock = HashMap::from([("nail", 3), ("bolt", 0)]);
    stock.retain(|name, left| {
        println!("{name}");
        *left > 0
    });
    println!("{}", stock.len());
}
"#,
        |d| {
            assert_eq!(styles(d, "stock", 4, 17.), ["solid"]);
            assert_eq!(styles(d, "stock", 6, 17.), ["lent"]);
            assert_eq!(styles(d, "stock", 8, 17.), ["solid"]);
        },
    );
    draw(
        "held_retain_field",
        r#"struct Shelf {
    items: Vec<u32>,
    limit: u32,
}

impl Shelf {
    fn tidy(&mut self) {
        self.items.retain(|weight| {
            let keep = *weight <= self.limit;
            keep
        });
        println!("{}", self.items.len());
    }
}

fn main() {
    Shelf { items: vec![2, 90], limit: 10 }.tidy();
}
"#,
        |d| {
            assert_eq!(styles(d, "self.items", 7, 17.), ["solid"]);
            assert_eq!(styles(d, "self.items", 9, 17.), ["lent"]);
            assert_eq!(styles(d, "self.limit", 9, 17.), ["hollow"]);
            assert_eq!(styles(d, "self.items", 11, 17.), ["solid"]);
        },
    );
    // The iterator keeps this one and runs it later. The closure still can't
    // hold a borrow of `nums`.
    draw(
        "held_kept",
        r#"fn main() {
    let mut nums = vec![1, 2, 3, 4];
    let even = nums.extract_if(.., |n| {
        println!("{n}");
        *n % 2 == 0
    });
    println!("{}", even.count());
}
"#,
        |d| {
            assert_eq!(styles(d, "nums", 4, 17.), ["lent"]);
            assert!(d.descendants().filter_map(|n| n.attribute("data-tooltip-text")).all(|t| !t.contains("while the closure runs")));
        },
    );
    draw(
        "held_reserved",
        r#"fn main() {
    let mut prices = vec![4, 12];
    prices.push(
        prices.len()
    );
    println!("{prices:?}");
}
"#,
        |d| {
            assert_eq!(styles(d, "prices", 3, 17.), ["hollow"]);
            assert_eq!(styles(d, "prices", 5, 17.), ["solid"]);
        },
    );
}

// A reborrow through `r` that no single field names. A shared one leaves
// `r` readable.
fn split(r: &str) -> String {
    format!(
        r#"fn mark(pair: &mut [String; 2]) {{
    let r = pair;
    let {r} = r;
    println!("{{first}}");
    println!("{{second}}");
    println!("-");
}}

fn main() {{
    mark(&mut [String::new(), String::new()]);
}}
"#
    )
}

#[test]
fn a_reference_is_lent_while_a_pattern_borrows_through_it() {
    expect("held_split", &split("[first, second]"), "r", &[(3, "lent"), (4, "lent")]);
}

#[test]
fn a_cursor_is_lent_until_it_moves_on() {
    draw(
        "held_cursor",
        r#"struct Node {
    val: i32,
    next: Option<Box<Node>>,
}

fn bump(head: &mut Option<Box<Node>>) {
    let mut cur = head;
    while let Some(node) = cur {
        node.val += 1;
        cur = &mut node.next;
    }
}

fn main() {
    let mut list = Some(Box::new(Node { val: 1, next: None }));
    bump(&mut list);
}
"#,
        |d| {
            // The second lane is the way out, still grey.
            assert_eq!(styles(d, "cur", 8, 17.), ["lent", "dashed"]);
            assert_eq!(styles(d, "cur", 9, 17.), ["lent", "dashed"]);
        },
    );
}

// `vr` is declared outside the arm, `word` inside it.
fn inner(lent: &str) -> String {
    format!(
        r#"fn main() {{
    let found = Some(String::from("abc"));
    let outer = String::from("x");
    let mut vr = vec!["-"];
    if let Some(word) = found {{
        vr.push({lent}.as_str());
        println!("{{word}}");
    }}
    println!("-");
    println!("{{outer}}");
}}
"#
    )
}

#[test]
fn a_holder_ends_with_a_lender_that_goes_out_of_scope() {
    expect("held_scope", &inner("word"), "vr", &[(8, "dashed"), (9, "dashed")]);
    expect("held_scope_other", &inner("outer"), "vr", &[(8, "solid"), (9, "solid")]);
}

// One line passes both arms. rustc still takes a use of `vr` in the `None`
// arm; after the `match` it takes none, whichever arm ran.
#[test]
fn a_line_beside_two_arms_changes_where_they_meet() {
    draw(
        "held_scope_arms",
        r#"fn main() {
    let found = Some(String::from("abc"));
    let mut vr = vec!["-"];
    match found {
        Some(word) => {
            vr.push(word.as_str());
        }
        None => {
            println!("none");
        }
    }
    println!("-");
}
"#,
        |d| {
            for row in [6, 7, 8, 9, 10] {
                assert_eq!(styles(d, "vr", row, 17.), ["solid"], "below L{row}");
            }
            assert_eq!(styles(d, "vr", 11, 17.), ["dashed"]);
            assert_eq!(styles(d, "vr", 12, 17.), ["dashed"]);
            let said = d.descendants().filter_map(|n| n.attribute("data-tooltip-text")).any(|t| {
                let t = t.split(['<', '>']).step_by(2).collect::<String>();
                t.contains("after the match. It may still borrow from word, which goes out of scope on L7.")
            });
            assert!(said, "no words about word");
        },
    );
}

// The assignment ends the use of `label.name` until `label` gets a new
// value, all in one arm. Without an `else` nothing else is beside it.
#[test]
fn a_holder_that_gets_a_new_value_in_the_same_arm() {
    draw(
        "held_if",
        r#"struct Tag {
    size: u32,
}

fn main() {
    let mut left = Tag { size: 1 };
    let right = Tag { size: 2 };
    let mut label = &left;
    if right.size > 1 {
        left.size = 5;
        label = &right;
    }
    println!("{}", label.size);
}
"#,
        |d| {
            assert_eq!(styles(d, "label.size", 10, 17.)[0], "dashed");
            assert_eq!(styles(d, "label.size", 12, 17.), ["hollow"]);
        },
    );
}

// Below L9 `desk` is still whole, below L10 one of its fields is lent.
#[test]
fn a_reference_is_lent_from_the_row_of_the_reborrow_on() {
    draw(
        "held_part",
        r#"struct Shop {
    items: Vec<String>,
    sold: u32,
}

fn main() {
    let mut shop = Shop { items: vec![String::new()], sold: 0 };
    let desk = &mut shop;
    println!("-");
    let items = &mut desk.items;
    items.push(String::from("nail"));
    items.push(String::from("screw"));
    desk.sold += 2;
    println!("{}", desk.sold);
}
"#,
        |d| {
            assert_eq!(styles(d, "desk", 9, 17.), ["solid"]);
            assert_eq!(styles(d, "desk", 10, 17.), ["lent"]);
            assert_eq!(styles(d, "desk", 11, 17.), ["lent"]);
            assert_eq!(styles(d, "desk", 12, 17.), ["solid"]);
        },
    );
}

// The loan that a `return` takes away is over on the line that goes on.
#[test]
fn a_returned_borrow_does_not_restrict_the_line_below() {
    draw(
        "held_returned",
        r#"struct Shelf {
    names: Vec<String>,
}

impl Shelf {
    fn slot(&mut self, name: &str) -> &mut String {
        if let Some(i) = self.names.iter().position(|n| n == name) {
            return &mut self.names[i];
        }
        self.names.push(name.to_string());
        self.names.last_mut().unwrap()
    }
}

fn main() {
    let mut shelf = Shelf { names: vec![] };
    shelf.slot("a").push('!');
}
"#,
        |d| {
            assert_eq!(styles(d, "self", 9, 17.), ["solid"]);
            assert_eq!(styles(d, "self.names", 9, 17.), ["solid"]);
        },
    );
    // The way out has a jump of its own at the end of the function.
    draw(
        "held_returned_slice",
        r#"fn squeeze(values: &mut [i32]) -> &[i32] {
    if values.is_empty() {
        return values;
    }
    let kept = 1;
    values[0] = kept;
    values
}

fn main() {
    println!("{:?}", squeeze(&mut [3, 1]));
}
"#,
        |d| {
            assert_eq!(styles(d, "values", 4, 17.), ["solid"]);
            assert_eq!(styles(d, "values", 5, 17.), ["solid"]);
            assert_eq!(styles(d, "values", 7, 17.), ["hollow"]);
        },
    );
}

// The item of an iterator over `&mut`, out of a tuple pattern.
#[test]
fn a_field_of_an_item_can_be_changed_until_the_pass_ends() {
    draw(
        "held_item_field",
        r#"struct Team {
    name: String,
    points: usize,
}

fn main() {
    let mut teams = vec![Team { name: String::from("Reds"), points: 1 }];
    for (i, team) in teams.iter_mut().enumerate() {
        team.points += i;
        if team.points > 0 {
            team.name.push('*');
        }
    }
    println!("{}", teams[0].name);
}
"#,
        |d| {
            assert_eq!(styles(d, "team.name", 9, 17.), ["solid"]);
            assert_eq!(styles(d, "team.points", 11, 17.), ["solid"]);
        },
    );
}

// Below its arm a lane goes on to the join, or past the loop after `break`.
// The loan is over there: `name` was last used in the loop.
#[test]
fn a_field_can_be_changed_on_the_way_out_of_an_arm() {
    draw(
        "held_way_out",
        r#"struct User {
    name: String,
}

fn rename(user: &mut User, options: &[&str]) {
    let name = &mut user.name;
    for option in options {
        if option.is_empty() {
            break;
        }
        name.push_str(option);
    }
    user.name.push('.');
}

fn main() {
    let mut user = User { name: String::from("x") };
    rename(&mut user, &["Al", ""]);
}
"#,
        |d| {
            for row in [10, 11] {
                let mut looks = styles(d, "user.name", row, 17.);
                looks.sort();
                assert_eq!(looks, ["lent", "solid"], "below L{row}");
            }
        },
    );
}

// Each arm asks at its own points, from the test on. Only the first has the
// loan there.
#[test]
fn a_field_can_be_changed_on_the_way_into_an_arm() {
    draw(
        "held_way_in",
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
    println!("{}", kettle.pour());
}
"#,
        |d| {
            assert_eq!(styles(d, "self.water", 7, 27.), ["lent", "solid", "solid"]);
            // The first two lanes are grey beside the arm of `None`.
            assert_eq!(styles(d, "self.water", 15, 17.), ["dashed", "dashed", "solid"]);
        },
    );
}

// The `None` arm has no mark of `self`. rustc ended the borrow of
// `self.water` on the way into it.
#[test]
fn a_loan_that_ends_at_the_test_does_not_restrict_an_arm() {
    draw(
        "held_none_arm",
        r#"struct Kettle {
    water: Option<u32>,
}

impl Kettle {
    fn pour(&mut self) -> u32 {
        match &mut self.water {
            Some(level) => {
                *level -= 1;
                1
            }
            None => 0,
        }
    }
}

fn main() {
    let mut kettle = Kettle { water: Some(2) };
    println!("{}", kettle.pour());
}
"#,
        |d| {
            // The second lane is the `None` arm, still grey.
            assert_eq!(styles(d, "self", 8, 17.), ["lent", "dashed"]);
            assert_eq!(styles(d, "self", 11, 17.), ["solid"]);
        },
    );
    // The lane of `None` passes beside the arm of `Some(_)` first.
    draw(
        "held_none_lane",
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
            None => {
                0
            }
        }
    }
}

fn main() {
    let mut kettle = Kettle { water: Some(2) };
    println!("{}", kettle.pour());
}
"#,
        |d| {
            assert_eq!(styles(d, "self", 11, 17.), ["solid", "solid"]);
            assert_eq!(styles(d, "self", 15, 17.), ["solid"]);
        },
    );
}
