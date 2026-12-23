//! What a page says about itself.
use crate::account::Texts;
use crate::facts::marks::{End, Mark, MarkKind, Marks, Without};

/// A mark one hovers over to learn something. (A header and the ƒ at an
/// arrow's end show their name, a frame and the code are plain.)
fn needs_text(m: &Mark) -> bool {
    // (A field at the closing brace of which nothing is dropped: nothing happens to it there.)
    if m.kind == MarkKind::Dot && (m.without.contains(&Without::ScopeEnds) || m.without.contains(&Without::PathEnds)) && m.column().is_some_and(|c| c.places.iter().any(|p| !p.projection.is_empty())) { return false; }
    matches!(m.kind, MarkKind::Dot | MarkKind::Line { .. } | MarkKind::StopBar | MarkKind::Bracket | MarkKind::Arrow | MarkKind::Call | MarkKind::Static)
}

/// A fork or a join of the paths at which nothing differs for the variable: it
/// may stay silent. (Not if its line shows something else from there on.)
fn only_paths(marks: &Marks, m: &Mark) -> bool {
    let Some((row, _)) = m.rows.filter(|_| m.kind == MarkKind::Dot && m.events.is_empty() && !m.without.iter().any(|w| matches!(w, Without::NeverReturns | Without::ParameterArrives))) else { return false };
    let mut shows = marks.list.iter().filter(|l| matches!(l.kind, MarkKind::Line { .. }) && l.body == m.body && l.column() == m.column() && l.rows.is_some_and(|r| r.0 == row || r.1 == row)).map(|l| l.state.map(|s| s.shows));
    shows.next().is_some_and(|first| shows.all(|s| s == first))
}

/// The warning of a page with marks that have no text.
pub(crate) fn warning(marks: &Marks, texts: &Texts) -> Option<String> {
    let silent: Vec<&Mark> = marks.list.iter().zip(&texts.of).filter(|(m, t)| needs_text(m) && t.is_empty() && !only_paths(marks, m)).map(|(m, _)| m).collect();
    if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { for m in &silent { eprintln!("ACCOUNT silent {:?} {:?} on {:?} to {:?} state {:?} path {:?} events {:?} without {:?}", m.kind, m.rows, m.on, m.to, m.state, m.path, m.events, m.without); } }
    let mut lines: Vec<usize> = silent.iter().filter_map(|m| m.rows.map(|r| crate::row_space::shown_line(r.0.0))).collect();
    lines.sort_unstable();
    lines.dedup();
    let mut names: Vec<&str> = silent.iter().filter_map(|m| match m.on.as_ref()? { End::Column(c) => Some(c.label.as_str()), End::Function(f) | End::Static(f) => Some(f.as_str()), _ => None }).collect();
    names.sort_unstable();
    names.dedup();
    let some = |all: Vec<String>| if all.len() > 5 { format!("{} and {} more", all[..5].join(", "), all.len() - 5) } else { all.join(", ") };
    let (it, has) = match silent.len() { 0 => return None, 1 => ("one mark".to_owned(), "has") , n => (format!("{n} marks"), "have") };
    Some(format!("This figure isn't complete: {it} {has} no explanation ({}; {}). Please report it at {} with your snippet.",
        some(lines.iter().map(|l| format!("L{l}")).collect()), some(names.iter().map(|n| (*n).to_owned()).collect()), crate::ISSUES_URL))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::marks::{Column, LineState, Path, Shows};
    use crate::row_space::ModelRow;

    fn mark(kind: MarkKind, row: usize) -> Mark {
        let on = Some(End::Column(Column { hash: 1, body: Some(1), places: vec![], label: "x".into() }));
        Mark { kind, body: Some(1), on, to: None, rows: Some((ModelRow(row), ModelRow(row))), events: vec![], path: Path::default(), state: None, asked: None, because: Vec::new(), gone: Vec::new(), goes: Vec::new(), falls: None, without: vec![] }
    }

    #[test]
    fn a_page_warns_only_of_a_mark_that_needs_a_text() {
        let marks = Marks { list: vec![mark(MarkKind::Header, 1), mark(MarkKind::Dot, 2), mark(MarkKind::Dot, 3)], elements: vec![] };
        let texts = |of: [&str; 3]| Texts { of: of.map(str::to_owned).to_vec(), claims: vec![vec![]; 3], refused: vec![], repaired: vec![], unlinked: 0, unnamed: 0, too_many: 0, vars: Default::default(), plain: vec![Default::default(); 3] };
        assert_eq!(warning(&marks, &texts(["", "a", "b"])), None);
        let said = warning(&marks, &texts(["", "a", ""])).unwrap();
        // A dot between two pieces of a line that show the same is no gap; if they differ, it is.
        let line = |a: usize, b: usize, shows| Mark { rows: Some((ModelRow(a), ModelRow(b))), state: Some(LineState { shows, waits: false, runs: true }), ..mark(MarkKind::Line { beside: false }, a) };
        let with = |below| Marks { list: vec![mark(MarkKind::Dot, 2), line(1, 2, Shows::All), line(2, 3, below)], elements: vec![] };
        assert_eq!(warning(&with(Shows::All), &texts(["", "a", "a"])), None);
        assert!(warning(&with(Shows::Lent), &texts(["", "a", "a"])).is_some());
        assert!(said.starts_with("This figure isn't complete: one mark has no explanation (L3; x)."), "{said}");
    }
}
