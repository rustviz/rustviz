//! A dot needs a line: some stroke of its column reaches it. Two kinds of
//! dot stand alone by convention, because nothing is held above or below
//! them:
//!
//! - a value that comes and goes on one row (an unused temporary, a
//!   parameter of a one-line function, a reference nothing uses again);
//! - the end of a scope whose variable holds nothing any more: its value
//!   was moved out, or it is a reference and its last use is over.
//!
//! Whether a dot has words is another rule's question.

use super::geometry::{dots_reached, parse, Reached};
use std::collections::HashMap;

/// The end of a variable's scope, on every path or on one.
const SCOPE_END: &[&str] = &["owner_go_out_of_scope", "ref_go_out_of_scope", "scope_end", "exit_path_scope_end"];
/// Events that put a value into a column.
const INIT: &[&str] = &["acquire", "copy", "static_borrow", "mutable_borrow", "init_ref_param"];
/// Events after which the column holds nothing.
const GONE: &[&str] = &["move", "static_die", "mutable_die", "hold_end", "loan_end", "last_use", "manually_drop_by_hand",
    "closure_call", "temporary_drop", "exit_path_move", "loop_exit_move"];
/// How a mark says that a reference it stores is not used again.
const UNUSED: &[&str] = &["no further direct uses of this reference", "never uses the reference it puts in"];

fn has(d: &Reached, events: &[&str]) -> bool { d.events.iter().any(|e| events.contains(&e.as_str())) }

/// `self@b3_p1.items` is a place of the variable `self@b3_p1`.
fn variable(var: &str) -> &str { var.split('.').next().unwrap_or(var) }

fn stands_alone(d: &Reached, dots: &[Reached], column: &[&Reached]) -> bool {
    if column.iter().all(|o| o.line == d.line) { return true }
    if has(d, INIT) {
        // (Its end is on the same row, in this dot or in one beside it.)
        let on_row = || column.iter().filter(|o| o.line == d.line);
        return on_row().any(|o| has(o, GONE) || has(o, SCOPE_END) || UNUSED.iter().any(|w| o.tip.contains(w)));
    }
    if !d.events.iter().all(|e| SCOPE_END.contains(&e.as_str())) { return false }
    let is_reference = |o: &Reached| has(o, &["ref_go_out_of_scope"]);
    if is_reference(d) { return true }
    // A place behind a reference: the reference's last use ends it too.
    if d.var.contains('.') && dots.iter().any(|o| o.var == variable(&d.var) && is_reference(o)) { return true }
    // A value the loop's next pass would still hold (`loop_end` ends the
    // drawn pass), but which every way out of the loop has moved.
    let above = || column.iter().filter(|o| o.at.1 < d.at.1);
    if above().any(|o| has(o, GONE)) && above().filter(|o| !has(o, SCOPE_END))
        .max_by(|a, b| a.at.1.total_cmp(&b.at.1)).is_some_and(|o| has(o, &["loop_end"])) { return true }
    // An owner: its value went away above, and no new one came.
    above().filter(|o| has(o, GONE) || has(o, INIT))
        .max_by(|a, b| a.at.1.total_cmp(&b.at.1)).is_some_and(|o| has(o, GONE))
}

/// Every dot of the page that needs a line and has none: (kind, what and where).
pub fn findings(timeline: &str) -> Vec<(&'static str, String)> {
    let doc = roxmltree::Document::parse(timeline).expect("timeline svg parses");
    let dots = dots_reached(&parse(&doc));
    let mut columns: HashMap<&str, Vec<&Reached>> = HashMap::new();
    for d in &dots { columns.entry(d.hash.as_str()).or_default().push(d); }
    dots.iter().filter(|d| !d.by_line && !stands_alone(d, &dots, &columns[d.hash.as_str()])).map(|d| {
        let kind = if d.tip.trim().is_empty() { "dot-without-line-or-words" } else { "dot-without-line" };
        (kind, format!("{} at ({:.1}, {:.1}), line {}, column {}: no line of {} reaches it ({})",
            d.id, d.at.0, d.at.1, d.line, d.hash, d.var, d.events.join(" ")))
    }).collect()
}
