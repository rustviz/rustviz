//! What a mark says when the pointer is on it. Whether it is true is asked
//! elsewhere; here, whether it says anything.

use super::read::Said;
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

/// (Named by what it is, not by which one: the texts are being written kind
/// by kind.)
fn mark_without_text(p: &Program) -> Vec<Found> {
    // (That ways part or meet is no text of its own. What the page counts as a
    // gap besides is `texts-withheld`.)
    let only_ways = |s: &super::read::Said| p.mark(&s.id).is_some_and(|m| m.kind == super::list::Kind::Dot && m.events.is_empty());
    speaks(p).filter(|(s, _)| s.text.trim().is_empty() && !only_ways(s)).map(|(s, kind)| {
        let what = if s.events.is_empty() { kind.to_owned() } else { format!("{} of {}", kind.split(' ').next().unwrap(), s.events.join("+")) };
        found(what, s.id.clone())
    }).collect()
}
