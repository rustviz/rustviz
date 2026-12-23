//! What a mark says when the pointer is on it. Whether it is true is asked
//! elsewhere; here, whether it says anything.

use super::read::{Said, Triangle};
use super::shape::near;
use super::{found, shape, Found, Program, Rule};

pub const RULES: &[Rule] = &[
    Rule { name: "mark-without-text", says: "a mark answers the pointer with nothing", look: mark_without_text },
];

/// Every mark that answers the pointer, by the kind of thing it is.
pub fn speaks(p: &Program) -> impl Iterator<Item = (&Said, &'static str)> {
    let page = &p.page;
    let dot = |d| if shape::something_shows(page, d) { "dot" } else { "dot at which nothing shows" };
    page.strokes.iter().map(|s| (&s.said, "line")).chain(page.dots.iter().map(move |d| (&d.said, dot(d)))).chain(page.arrows.iter().map(|a| (&a.said, "arrow")))
        .chain(page.signs.iter().map(|s| (&s.said, "sign"))).chain(page.brackets.iter().map(|b| (&b.said, "bracket"))).chain(page.headers.iter().map(|h| (&h.said, "header")))
}

/// The dot at which a value's scope ends and nothing is dropped, by its events
/// and without a triangle: a number, a reference. The page says nothing there,
/// and the dot doesn't answer the pointer.
pub fn only_an_end(p: &Program, s: &Said) -> bool {
    s.events.iter().any(|e| e.ends_with("go_out_of_scope")) && s.events.iter().all(|e| e.ends_with("go_out_of_scope") || e == "use")
        && p.page.dots.iter().find(|d| d.said.id == s.id).is_some_and(|d| d.triangle == Triangle::None && !p.page.ticks.iter().any(|t| t.hash == s.hash && near(t.from, d.at) && t.triangle > Triangle::None))
}

/// (Named by what it is, not by which one: the texts are being written kind
/// by kind.)
fn mark_without_text(p: &Program) -> Vec<Found> {
    // (That ways part or meet is no text of its own. What the page counts as a
    // gap besides is `texts-withheld`.)
    let only_ways = |s: &super::read::Said| p.mark(&s.id).is_some_and(|m| m.kind == super::list::Kind::Dot && m.events.is_empty());
    speaks(p).filter(|(s, _)| s.text.trim().is_empty() && !only_ways(s) && !only_an_end(p, s)).map(|(s, kind)| {
        let what = if s.events.is_empty() { kind.to_owned() } else { format!("{} of {}", kind.split(' ').next().unwrap(), s.events.join("+")) };
        found(what, s.id.clone())
    }).collect()
}
