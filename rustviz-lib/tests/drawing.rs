//! Every program's page, read as it is drawn: is it whole, do its lines,
//! dots, arrows and signs meet and keep clear of each other, does every
//! value that goes somewhere have its arrow or sign, and does every mark
//! have a text? (What the page says of the code is `drawing_routes.rs`.)
//!
//! The pages are those with the lines from the control-flow graph
//! (`RV3_GRAPH_LINES=1`, which the tests set themselves). How they are read,
//! the rules, their damages and the list of what is wrong today
//! (`known.tsv`) are in `page/`; see `page/mod.rs`.

mod common;
mod page;

use page::{arrows, damage, form, known, shape, texts, Rule};

fn rules() -> Vec<Rule> { [form::RULES, shape::RULES, arrows::RULES, texts::RULES].into_iter().flatten().map(|r| Rule { ..*r }).collect() }

#[test]
fn drawings_hold() { page::hold(&rules()); }

#[test]
fn each_rule_notices_its_damage() { damage::all_noticed(&rules()); }

#[test]
fn the_list_and_the_damages_name_rules_there_are() {
    let rules: Vec<&str> = [form::RULES, shape::RULES, arrows::RULES, texts::RULES, page::values::RULES, page::events::RULES, page::ways::RULES].into_iter().flatten().map(|r| r.name).collect();
    known::names_rules(&rules);
    let lost: Vec<&str> = damage::DAMAGES.iter().map(|d| d.rule).filter(|r| !rules.contains(r)).collect();
    assert!(lost.is_empty(), "damages of rules that don't exist: {lost:?}");
}
