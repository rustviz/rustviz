//! What every program's page says of the code, against rustc: is the value
//! there where its line says so, and only there; has every move, loan, write
//! and drop its mark, and every mark its event; do the drawn ways go where
//! the code goes?
//!
//! The page's list of marks says what each line and dot stands for; `form.rs`
//! (in `drawing.rs`) holds that list against what is painted. rustc's side is
//! the compiler's own record of the code, `rustviz-plugin/src/rustc_events.rs`,
//! which shares nothing with the drawing. See `page/mod.rs`.

mod common;
mod page;

use page::{damage, events, values, ways, Rule};

fn rules() -> Vec<Rule> { [values::RULES, events::RULES, ways::RULES].into_iter().flatten().map(|r| Rule { ..*r }).collect() }

#[test]
fn drawings_say_what_rustc_does() { page::hold(&rules()); }

#[test]
fn each_rule_notices_its_damage() { damage::all_noticed(&rules()); }

/// A Box is dropped whatever it holds, unless its contents moved out: then it
/// is only freed, which has no sign.
#[test]
fn a_full_box_has_a_triangle_and_an_emptied_one_none() {
    use page::read::Triangle;
    let ends = |program: &str, line: usize| -> Vec<Triangle> {
        let p = page::Program::of(program).unwrap();
        p.page.dots.iter().filter(|d| d.said.line == line && d.said.id.starts_with("b@")).map(|d| d.triangle).collect()
    };
    assert_eq!(ends("box_deref_assign", 5), [Triangle::Filled]);
    assert!(ends("box_contents_move_string", box_end("box_contents_move_string")).iter().all(|t| *t == Triangle::None));
}

fn box_end(program: &str) -> usize { common::fixtures::read_corpus(program).lines().position(|l| l == "}").unwrap() + 1 }
