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

/// On either arm of the update one field comes from the old pair. Even
/// though it keeps its column, it leaves a different dot from the one at
/// which the new pair receives it. One of these arms also changes lanes.
#[test]
fn a_field_can_move_between_two_dots_in_the_same_column() {
    use page::read::far;

    let p = page::Program::of("known_bugs/1636_self_struct_update").unwrap().page;
    for (field, line) in [("pair.a", 19), ("pair.b", 17)] {
        let dot = |row| {
            let prefix = format!("{field}@L{row}:dot:");
            p.dots.iter().find(|d| d.said.id.starts_with(&prefix)).unwrap().at
        };
        let id = format!("{field}>{field}@L{line}:arrow:move");
        let arrow = p.arrows.iter().find(|a| a.said.id == id).unwrap();
        assert_eq!(arrow.heads.len(), 1);
        for (tip, center) in [(arrow.tail(), dot(line)), (arrow.heads[0][1], dot(20))] {
            assert!((5.0..=6.0).contains(&far(tip, center)), "{id} at {tip:?} misses {center:?}");
        }
    }
}

#[test]
fn a_call_sign_keeps_its_space_among_shared_pattern_arrows() {
    let p = page::Program::of("rare/nested_guard_bindings").unwrap();
    assert_eq!(p.page.arrows.len(), 12);
    assert!(p.page.signs.iter().any(|s| s.said.id.starts_with("x>drop@")));
    for name in ["arrow-over-sign", "arrow-too-close-to-mark", "arrow-end-loose"] {
        let rule = arrows::RULES.iter().find(|r| r.name == name).unwrap();
        let problems = (rule.look)(&p);
        assert!(problems.is_empty(), "{name} {problems:?}");
    }
}
