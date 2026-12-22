//! A lane beside another arm's code is drawn dashed. A value that is lent
//! mutably on that way isn't free there, so its lane looks lent.
use super::*;

fn decision_leg(d: &Document<'_>, key: &str) -> String {
    let mark = port_id(d, key).attribute("data-rv-mark").unwrap();
    let leg = mark.split(';').find_map(|p| p.strip_prefix("g=")).unwrap();
    leg.to_owned()
}

/// Whether each piece of a variable's dashed lane on one arm looks lent.
fn lent(d: &Document<'_>, var: &str, leg: &str) -> Vec<bool> {
    d.descendants()
        .filter(|n| {
            n.has_tag_name("polygon")
                && n.attribute("data-rv-kind") == Some("branch_line")
                && n.attribute("data-rv-label").or(n.attribute("data-rv-var")) == Some(var)
                && n.attribute("data-rv-leg") == Some(leg)
                && n.attribute("data-rv-state").is_some_and(|s| s.ends_with("_gray"))
        })
        .map(|n| n.next_sibling_element().is_some_and(|line| line.attribute("class") == Some("lent")))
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
            // rustc refuses `&cart.items` there (E0502), and `&*cart` with it.
            for var in ["cart.items", "cart"] {
                let looks = lent(d, var, &other);
                assert!(!looks.is_empty() && looks.iter().all(|&l| l), "{var}: {looks:?}");
            }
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
            assert!(!lent(d, "left", &other).contains(&true));
        },
    );
}
