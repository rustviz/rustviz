//! A lane beside another arm's code is drawn dashed. A value that is lent
//! mutably on that way isn't free there, so its lane looks lent.
use super::*;

fn decision_leg(d: &Document<'_>, key: &str) -> String {
    let mark = port_id(d, key).attribute("data-rv-mark").unwrap();
    let leg = mark.split(';').find_map(|p| p.strip_prefix("g=")).unwrap();
    leg.to_owned()
}

/// The states of a variable's strokes on one arm's lane.
fn states<'a>(d: &'a Document<'_>, var: &str, leg: &str) -> Vec<&'a str> {
    d.descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("branch_line")
                && n.attribute("data-rv-label").or(n.attribute("data-rv-var")) == Some(var)
                && n.attribute("data-rv-leg") == Some(leg)
        })
        .filter_map(|n| n.attribute("data-rv-state"))
        .collect()
}

#[test]
fn lent_lane_beside_a_branch_that_returns() {
    inspect_turn(
        "lent_lane_beside_a_branch_that_returns",
        r#"struct Cart {
    items: Vec<String>,
    open: bool,
}

fn add_item(cart: &mut Cart, item: String) {
    let items = &mut cart.items;
    if items.contains(&item) {
        println!("{} items", items.len());
        return;
    }
    items.push(item);
    cart.open = true;
}
"#,
        |d| {
            let lane = decision_leg(d, "cart.items@L9:dot:mutable_reacquire");
            let other = lane.replace(".0", ".1");
            let states = states(d, "cart.items", &other);
            assert!(!states.is_empty());
            // rustc refuses `&cart.items` there (E0502).
            assert!(
                states.iter().all(|s| *s == "revoked_privilege"),
                "{states:?}"
            );
        },
    );
}

#[test]
fn lent_lane_not_after_the_borrow_is_over() {
    inspect_turn(
        "lent_lane_not_after_the_borrow_is_over",
        r#"fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let mut left = Some(&a);
    let mut right = Some(&b);
    match (&mut left, &mut right) {
        (Some(first), Some(second)) => {
            std::mem::swap(second, first);
            let _ = (*first, *second);
        }
        _ => return,
    }
    println!("{left:?} {right:?}");
}
"#,
        |d| {
            // The arm starts free. Nothing on it lends the value again.
            let lane = decision_leg(d, "left@L9:dot:mutable_reacquire");
            let other = lane.replace(".0", ".1");
            let states = states(d, "left", &other);
            assert!(states.contains(&"full_privilege"), "{states:?}");
            assert!(!states.contains(&"revoked_privilege"), "{states:?}");
        },
    );
}
