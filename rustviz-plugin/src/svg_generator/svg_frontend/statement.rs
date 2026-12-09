//! S4: structured tooltip statements and the single tooltip serializer.
//!
//! Tooltips are built from structured [`Statement`] / [`LogoNote`] values and
//! serialized once at SVG element emission (`serialize_tooltip` /
//! `serialize_raw`). No pass scans finished SVG attributes (`sentence_tooltips`
//! and `finish_tooltips` are deleted), no `PANIC_LEG` sentinels (`\u{3}`/`\u{4}`)
//! or `SCOPE_MARK`s cross into attribute values, and no English word lists
//! (`STARTERS`, `code_field_names`) rewrite prose after the fact.

use crate::expr_visitor_utils::display_text;
use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};

const BR: &str = "&lt;br&gt;";
const BULLET: &str = "• ";

/// D43/D46/D58.1: a note attached to a call's `ƒ` logo, carrying whether it
/// describes another row (`"At L<n>: …"`) or a silent callee (`"Inside `f`: …"`)
/// so `timeline_panel` never parses English prefixes (`off_row_note` deleted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LogoNote {
    pub(crate) text: String,
    pub(crate) off_row: bool,
}

impl LogoNote {
    pub(crate) fn on_row(text: String) -> Self {
        Self { text, off_row: false }
    }

    pub(crate) fn off_row(text: String) -> Self {
        Self { text, off_row: true }
    }
}

/// One structured tooltip statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Statement {
    pub(crate) bullet: bool,
    pub(crate) panic_leg: bool,
    pub(crate) clauses: Vec<String>,
}

impl Statement {
    pub(crate) fn plain(text: impl Into<String>) -> Self {
        Self {
            clauses: vec![text.into()],
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn with_panic_leg(mut self, panic_leg: bool) -> Self {
        self.panic_leg = panic_leg;
        self
    }

    pub(crate) fn with_bullet(mut self, bullet: bool) -> Self {
        self.bullet = bullet;
        self
    }

    pub(crate) fn text(&self) -> String {
        self.clauses.join(" ")
    }
}

/// Filter out macro panic-leg statements whenever any other statement exists
/// on the mark (D41.1, replacing the `\u{3}`/`\u{4}` `PANIC_LEG` sentinels).
pub(crate) fn filter_panic_legs<T>(items: Vec<T>, has_other_notes: bool, is_panic: impl Fn(&T) -> bool) -> Vec<T> {
    if (has_other_notes || items.iter().any(|x| !is_panic(x))) && items.iter().any(&is_panic) {
        items.into_iter().filter(|x| !is_panic(x)).collect()
    } else {
        items
    }
}

/// Single serializer for structured [`Statement`] lists.
pub(crate) fn serialize_tooltip(statements: &[Statement]) -> String {
    let kept = filter_panic_legs(statements.to_vec(), false, |s| s.panic_leg);
    let dropped_panic = kept.len() < statements.len();
    let single_after_filter = dropped_panic && kept.len() == 1;
    let lines: Vec<String> = kept
        .into_iter()
        .map(|s| {
            let body = s.text();
            if s.bullet && !single_after_filter {
                format!("{BULLET}{body}")
            } else {
                body
            }
        })
        .collect();
    serialize_lines(lines)
}

/// Single serializer entry point for tooltip strings at SVG element emission:
/// strips `SCOPE_MARK`, splits on `&lt;br&gt;`, consolidates notes, formats
/// each sentence without `STARTERS` or `code_field_names`, capitalizes
/// plain-text starts, and XML-escapes bare `<` / `&` in one pass.
pub(crate) fn serialize_raw(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let clean = display_text(raw);
    let stmts: Vec<Statement> = clean
        .split(BR)
        .map(|line| match line.strip_prefix(BULLET) {
            Some(rest) => Statement::plain(rest).with_bullet(true),
            None => Statement::plain(line),
        })
        .collect();
    serialize_tooltip(&stmts)
}

fn serialize_lines(lines: Vec<String>) -> String {
    let lines = super::tooltip_merge::consolidate(lines);
    let multi = lines.iter().filter(|l| !l.trim().is_empty()).count() > 1;
    lines
        .iter()
        .map(|line| format_note(line, multi))
        .collect::<Vec<_>>()
        .join(BR)
}

/// Format one tooltip note: collapse doubled sentence periods, capitalize a
/// plain-text start (leaving code spans untouched), terminate multi-note lines
/// with a period, and XML-escape bare `<` and `&` in one pass.
fn format_note(line: &str, terminate: bool) -> String {
    let clean = display_text(line);
    let lead = clean.len() - clean.trim_start().len();
    let (indent, body) = clean.split_at(lead);
    let (bullet, body) = match body.strip_prefix(BULLET) {
        Some(rest) => (BULLET, rest),
        None => ("", body),
    };

    // Split into plain-text runs and already-escaped code spans (opaque).
    let mut parts: Vec<(bool, String)> = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find(SPAN_BEGIN) {
        let Some(j) = rest[i..].find(SPAN_END).map(|j| i + j + SPAN_END.len()) else {
            break;
        };
        if i > 0 {
            parts.push((false, rest[..i].to_owned()));
        }
        parts.push((true, rest[i..j].to_owned()));
        rest = &rest[j..];
    }
    if !rest.is_empty() {
        parts.push((false, rest.to_owned()));
    }

    for (k, (is_code, text)) in parts.iter_mut().enumerate() {
        if *is_code {
            continue;
        }
        // Collapse doubled sentence periods ("scope.. Any" -> "scope. Any"),
        // leaving ellipses ("..."), ranges ("[1..3]"), and pattern rests
        // ("P { a, .. }") alone.
        let mut from = 0;
        while let Some(i) = text[from..].find("..").map(|i| from + i) {
            let run = text[i..].chars().take_while(|&c| c == '.').count();
            let after = text[i + run..].chars().next();
            if run == 2
                && after.is_none_or(|c| c == ' ')
                && !text[..i].ends_with(|c: char| {
                    c.is_ascii_digit() || c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',')
                })
            {
                text.replace_range(i..i + 2, ".");
            }
            from = i + run.min(2).max(1);
        }
        // Capitalize a note that starts with plain lowercase text (never a code span).
        if k == 0 {
            if let Some(first) = text.chars().next() {
                if first.is_ascii_lowercase() {
                    let upper = first.to_ascii_uppercase().to_string();
                    text.replace_range(0..first.len_utf8(), &upper);
                }
            }
        }
        *text = escape_xml_attr(text);
    }

    let mut out: String = parts.into_iter().map(|(_, t)| t).collect();
    if terminate {
        let trimmed = out.trim_end().len();
        out.truncate(trimmed);
        let closed = out
            .strip_suffix(')')
            .is_some_and(|h| h.ends_with(['.', '?', '!']));
        if !out.is_empty() && !closed && !out.ends_with(['.', '?', '!', ':']) {
            out.push('.');
        }
    }
    format!("{indent}{bullet}{out}")
}

/// Escape bare `<` and bare `&` (not already starting a valid XML entity) for
/// `data-tooltip-text="..."` XML attribute values.
pub(crate) fn escape_xml_attr(text: &str) -> String {
    if !text.contains(['<', '&']) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        match ch {
            '<' => out.push_str("&lt;"),
            '&' if !starts_entity(&text[i..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

fn starts_entity(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('&') else { return false };
    let Some(end) = rest.find(';') else { return false };
    let name = &rest[..end];
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else if let Some(dec) = name.strip_prefix('#') {
        !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit())
    } else {
        matches!(name, "lt" | "gt" | "amp" | "quot" | "apos")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::hover_messages::styled_name_html;

    #[test]
    fn escapes_bare_lt_and_amp_without_double_escaping() {
        let input = "the Vec<String> & &amp;lt; and &quot;quoted&quot; & &x";
        let escaped = escape_xml_attr(input);
        assert_eq!(
            escaped,
            "the Vec&lt;String> &amp; &amp;lt; and &quot;quoted&quot; &amp; &amp;x"
        );
    }

    #[test]
    fn capitalizes_plain_start_only_and_keeps_code_span_lowercase() {
        let x = styled_name_html("x");
        assert_eq!(
            serialize_raw("a shared reference to &lt;T&gt;"),
            "A shared reference to &lt;T&gt;"
        );
        assert_eq!(
            serialize_raw(&format!("{x} is moved")),
            format!("{x} is moved")
        );
    }

    #[test]
    fn panic_legs_filtered_structurally_without_sentinels() {
        let stmts = vec![
            Statement::plain("x is borrowed").with_bullet(true),
            Statement::plain("On unwind, borrow ends").with_bullet(true).with_panic_leg(true),
        ];
        assert_eq!(serialize_tooltip(&stmts), "X is borrowed");
    }
}
