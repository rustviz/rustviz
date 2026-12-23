//! S4: structured tooltip statements and the single tooltip serializer.
//!
//! Tooltips are built from structured [`Statement`] / [`LogoNote`] values
//! carrying typed [`PathQualifier`]s, [`StmtKind`]s and sentence [`Clause`]s
//! until one serialization pass (`serialize_tooltip_tagged` / `serialize_plain`).
//! Nothing scans finished SVG attributes and nothing parses generated English
//! back.

use crate::expr_visitor_utils::display_text;
use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};

const BR: &str = "&lt;br&gt;";
const BULLET: &str = "• ";


/// Single serializer for plain tooltips (column headers, simple arrows,
/// inactive-arm strokes, single-line labels) without invoking `tooltip_merge`.
pub(crate) fn serialize_plain(raw: &str) -> String {
    if raw.is_empty() { return String::new(); }
    let lines: Vec<String> = display_text(raw).split(BR).map(str::to_owned).collect();
    serialize_formatted_lines(&lines)
}

fn serialize_formatted_lines(lines: &[String]) -> String {
    let flat: Vec<&str> = lines.iter().flat_map(|l| l.split(BR)).collect();
    let multi = flat.iter().filter(|l| !l.trim().is_empty()).count() > 1;
    flat.iter().map(|line| format_note(line, multi)).collect::<Vec<_>>().join(BR)
}

fn format_note(line: &str, terminate: bool) -> String {
    let clean = display_text(line);
    let (indent, body) = clean.split_at(clean.len() - clean.trim_start().len());
    let (bullet, body) = body.strip_prefix(BULLET).map_or(("", body), |rest| (BULLET, rest));
    let mut parts: Vec<(bool, String)> = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find(SPAN_BEGIN) {
        let Some(j) = rest[i..].find(SPAN_END).map(|j| i + j + SPAN_END.len()) else { break };
        if i > 0 { parts.push((false, rest[..i].to_owned())); }
        parts.push((true, rest[i..j].to_owned()));
        rest = &rest[j..];
    }
    if !rest.is_empty() { parts.push((false, rest.to_owned())); }

    for (k, (is_code, text)) in parts.iter_mut().enumerate() {
        if *is_code { continue; }
        let mut from = 0;
        while let Some(i) = text[from..].find("..").map(|i| from + i) {
            let run = text[i..].chars().take_while(|&c| c == '.').count();
            if run == 2 && text[i + run..].chars().next().is_none_or(|c| c == ' ')
                && !text[..i].ends_with(|c: char| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',')) {
                text.replace_range(i..i + 2, ".");
            }
            from = i + run.min(2).max(1);
        }
        if k == 0 {
            if let Some(first) = text.chars().next().filter(char::is_ascii_lowercase) {
                text.replace_range(0..first.len_utf8(), &first.to_ascii_uppercase().to_string());
            }
        }
        *text = escape_xml_attr(text);
    }

    let mut out: String = parts.into_iter().map(|(_, t)| t).collect();
    if terminate {
        out.truncate(out.trim_end().len());
        let closed = out.strip_suffix(')').is_some_and(|h| h.ends_with(['.', '?', '!']));
        if !out.is_empty() && !closed && !out.ends_with(['.', '?', '!', ':']) { out.push('.'); }
    }
    format!("{indent}{bullet}{out}")
}

/// Escape bare `<`, bare `"` and bare `&` (not already starting a valid XML
/// entity) for `data-tooltip-text="..."` XML attribute values.
pub(crate) fn escape_xml_attr(text: &str) -> String {
    if !text.contains(['<', '&', '"']) { return text.to_owned(); }
    let mut out = String::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        match ch {
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '&' if !starts_entity(&text[i..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

fn starts_entity(s: &str) -> bool {
    let Some(name) = s.strip_prefix('&').and_then(|r| r.split_once(';')).map(|(n, _)| n) else { return false };
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) { !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) }
    else if let Some(dec) = name.strip_prefix('#') { !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit()) }
    else { matches!(name, "lt" | "gt" | "amp" | "quot" | "apos") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::hover_messages::styled_name_html;

    #[test]
    fn escapes_bare_lt_and_amp_without_double_escaping() {
        assert_eq!(
            escape_xml_attr("the Vec<String> & &amp;lt; and &quot;quoted&quot; & &x"),
            "the Vec&lt;String> &amp; &amp;lt; and &quot;quoted&quot; &amp; &amp;x"
        );
    }

    #[test]
    fn capitalizes_plain_start_only_and_keeps_code_span_lowercase() {
        let x = styled_name_html("x");
        assert_eq!(serialize_plain("a shared reference to &lt;T&gt;"), "A shared reference to &lt;T&gt;");
        assert_eq!(serialize_plain(&format!("{x} is moved")), format!("{x} is moved"));
    }

}

