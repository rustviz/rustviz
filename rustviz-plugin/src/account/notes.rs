//! What a page says about itself.
use crate::account::Texts;
use crate::facts::marks::{End, Mark, MarkKind, Marks};

/// A mark one hovers over to learn something. (A header and the ƒ at an
/// arrow's end show their name, a frame and the code are plain.)
fn needs_text(m: &Mark) -> bool {
    matches!(m.kind, MarkKind::Dot | MarkKind::Line { .. } | MarkKind::StopBar | MarkKind::Bracket | MarkKind::Arrow | MarkKind::Call | MarkKind::Static)
}

/// The warning of a page with marks that have no text.
pub(crate) fn warning(marks: &Marks, texts: &Texts) -> Option<String> {
    let silent: Vec<&Mark> = marks.list.iter().zip(&texts.of).filter(|(m, t)| needs_text(m) && t.is_empty()).map(|(m, _)| m).collect();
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
