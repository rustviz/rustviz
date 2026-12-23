//! The words the page writes itself: a column's header, the name on a
//! function's sign and a closure's frame. The text of every other mark
//! comes from `account` (`page_texts`), which also overwrites these where
//! it has something to say.

use crate::expr_visitor_utils::display_text;
use crate::svg_generator::data::{Function, ShadowNote};

const SPAN_BEGIN: &str = "&lt;span style=&quot;font-family: 'Source Code Pro', Consolas, 'Ubuntu Mono', Menlo, 'DejaVu Sans Mono', monospace, monospace !important;&quot;&gt;";
const SPAN_END: &str = "&lt;/span&gt;";
const BR: &str = "&lt;br&gt;";

/// A column's header: its name, whether it is `mut`, and what tells it
/// apart from other variables of that name.
pub(crate) fn header(name: &str, mutability: &str, note: Option<&ShadowNote>) -> String {
    // (Declarations of differing mutability are each named by the note,
    // never one word for all.)
    let mixed = note.is_some_and(|n| !mixed_mutability_words(&n.mutability).is_empty());
    let mutability = if mixed { String::new() } else { format!(", {mutability}") };
    format!("{}{mutability}{}", styled_name_html(name), shadowed_name_note(name, note))
}

/// The name on a function's sign.
pub(crate) fn function_sign(f: &Function) -> String {
    if f.inline_closure { return f.name.clone(); }
    // (D19/D52: a call the student didn't write by name, by its construct:
    // "The indexing `s[0..i]`". Only the single renderer names one so.)
    if let Some(phrase) = &f.operator_phrase {
        let styled: String = phrase.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect();
        let mut chars = styled.chars();
        return chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    }
    let name = styled_name_html(&f.name);
    if f.operator { format!("The {name} operator") } else { name }
}

// Extra text for a column label: for a subscript (`s₂`), a variable
// that shadows an earlier one of the same name (`let s` while the first
// `s` is in scope, see `binding_name`); for a column of a variable whose
// same-named variables in separate scopes are a different kind of value
// and have columns of their own (#598), that it is a different variable
// from those. Empty for any other name.
fn shadowed_name_note(name: &str, note: Option<&ShadowNote>) -> String {
    let Some(note) = note else { return String::new() };
    let mut out = String::new();
    // nfix1 (F2): declarations of differing mutability, each named.
    let mixed = mixed_mutability_words(&note.mutability);
    if let (Some((base, _)), Some(shadowed)) = (crate::expr_visitor_utils::split_numbered_name(name), &note.shadows) {
        let base = String::from(crate::expr_visitor_utils::written_name(base));
        let declared = match note.lines.as_slice() {
            _ if !mixed.is_empty() => format!(
                "a column for distinct variables named {}, declared {mixed} (in different branches or blocks, so only one exists at a time)",
                styled_name_html(&base)),
            [one] => format!("a new variable named {}, declared on line {}", styled_name_html(&base), one),
            many => {
                let (last, init) = many.split_last().unwrap();
                let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
                format!(
                    "a column for distinct variables named {}, declared on lines {} and {} (in different branches or blocks, so only one exists at a time)",
                    styled_name_html(&base), init.join(", "), last
                )
            }
        };
        out += &format!(". {0} shadows {1}: it is {2}", styled_name_html(name), styled_name_html(shadowed), declared);
    } else if !mixed.is_empty() {
        out += &format!(". Declared {mixed} (in different branches or blocks, so only one exists at a time)");
    }
    if let Some((last, init)) = note.apart_from.split_last() {
        // (txfix18 C026: each line is a declaration of its own variable,
        // `if let Some(z) = a` and `let z = 3`: "the z declared on lines 4
        // and 9" would make them one.)
        let (lines, which) = if init.is_empty() {
            (format!("line {}", last), "the")
        } else {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            (format!("lines {} and {}", init.join(", "), last), "each")
        };
        out += &format!(
            ". A different variable from {which} {0} declared on {1} (separate scopes, so only one exists at a time)",
            styled_name_html(name), lines
        );
    }
    out
}

/// nfix1 (F2): "immutable on line 5 and mutable on line 9", for a column
/// whose declarations differ in mutability (`ShadowNote::mutability`).
/// Empty when they don't.
fn mixed_mutability_words(declarations: &[(usize, bool)]) -> String {
    if !declarations.iter().any(|&(_, m)| m != declarations[0].1) { return String::new(); }
    let lines = |mutable: bool| -> Vec<String> {
        let mut ls: Vec<usize> = declarations.iter().filter(|&&(_, m)| m == mutable).map(|&(l, _)| l).collect();
        ls.sort_unstable();
        ls.dedup();
        ls.iter().map(|l| l.to_string()).collect()
    };
    let group = |mutable: bool| {
        let ls = lines(mutable);
        let word = if mutable { "mutable" } else { "immutable" };
        match ls.split_last() {
            Some((last, [])) => format!("{word} on line {last}"),
            Some((last, init)) => format!("{word} on lines {} and {last}", init.join(", ")),
            None => String::new(),
        }
    };
    let first_mutable = declarations.iter().min_by_key(|&&(l, _)| l).is_some_and(|&(_, m)| m);
    let (a, b) = (group(first_mutable), group(!first_mutable));
    let comma = if lines(first_mutable).len() > 1 { "," } else { "" };
    format!("{a}{comma} and {b}")
}

/// How the closure written at `closure` is named: by the variable it is
/// bound to (`let inc = || ..`), as the closure passed to a call
/// (`map(|x| ..)`), or neither.
pub(crate) enum ClosureName {
    Bound(String),
    Passed(String),
    Other,
}

/// How often a closure's code runs and what its call does to it.
pub(crate) struct Runs {
    /// Its body moves a captured value out: at most once.
    pub once: bool,
    pub by_value: bool,
    pub is_copy: bool,
    pub has_by_value_capture: bool,
    pub captures: bool,
    pub callee_fnonce: bool,
    /// The row it is written on, where it captures, is in the frame.
    pub captures_inside: bool,
}

/// The placeholder for `ClosureFrame::def_row`'s line in its text.
pub(crate) const ROW: &str = "{ROW}";

/// The text of a closure's frame.
pub(crate) fn frame(closure: &ClosureName, Runs { once, by_value, is_copy, has_by_value_capture, captures, callee_fnonce, captures_inside }: Runs) -> String {
    let runs = if once { "runs when" } else { "runs each time" };
    match closure {
        ClosureName::Bound(name) => {
            let n = styled_name_html(name);
            let mut text = format!("Body of {n}: this code {runs} {n} is called, not when {n} is defined.");
            if once { text.push_str(&format!(" {n} can be called at most once: calling it consumes {n}.")); }
            else if by_value && is_copy && captures {
                text.push_str(" The FnOnce bound allows the callee to consume a copy of this closure (each call consumes one copy).");
            }
            else if by_value && has_by_value_capture {
                text.push_str(&format!(" Calling {n} through a FnOnce bound consumes it (its body does not move its captures out)."));
            }
            if captures_inside { text.push_str(&format!(" {n} captures its variables on L{ROW}, when it is defined.")); }
            text
        }
        named => {
            let what = match named {
                ClosureName::Passed(callee) => format!("the closure passed to {}", styled_name_html(callee)),
                _ => "the closure".to_owned(),
            };
            let mut text = format!("Body of {what}: this code {runs} the closure is called, not when it is created.");
            if once { text.push_str(" The closure can be called at most once: calling it consumes it."); }
            else if by_value && is_copy && captures {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume a copy of this closure (each call consumes one copy).");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes a copy of it (each call consumes one copy).");
                }
            }
            else if by_value && has_by_value_capture {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume the closure (its body does not move its captures out).");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes it (its body does not move its captures out).");
                }
            }
            else if by_value && captures {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume the closure.");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes it.");
                }
            }
            else if by_value {
                if callee_fnonce {
                    text.push_str(" This closure captures nothing. A FnOnce bound allows the callee to consume its copy.");
                } else {
                    text.push_str(" This closure captures nothing; calling it through a FnOnce trait or bound consumes its copy.");
                }
            }
            if captures_inside { text.push_str(&format!(" The closure captures its variables on L{ROW}, when it is created.")); }
            text
        }
    }
}

/// A name in code font for a tooltip, escaped (`escape_tooltip_name`).
pub(crate) fn styled_name_html(name: &str) -> String {
    format!("{SPAN_BEGIN}{}{SPAN_END}", escape_tooltip_name(name))
}

/// Escape a name (`s`, `p.x`, or an operator such as `<` or `&`) for a
/// tooltip. A tooltip is HTML stored in an SVG attribute that is written
/// without escaping (the span markup around names is already in its
/// escaped form, `&lt;span …&gt;`), so a name needs two levels: `<`
/// becomes `&lt;` in the HTML, which is `&amp;lt;` in the attribute. A
/// bare `<` or `&` made the SVG invalid XML (#376).
///
/// bkfix3: spaces inside a string literal are part of its value (`"   "`
/// is three spaces), but the page shows the tooltip as HTML, which
/// collapses a run of spaces to one. Each space of such a run is written
/// as `&nbsp;` (escaped twice, as above), so the literal reads as written.
/// Spaces outside literals (an expression split over lines) still collapse.
fn escape_tooltip_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '&' => out.push_str("&amp;amp;"),
            '<' => out.push_str("&amp;lt;"),
            '>' => out.push_str("&amp;gt;"),
            '"' => {
                // (A char literal `'"'` opens no string.)
                let char_lit = !in_str && i > 0 && chars[i - 1] == '\'' && chars.get(i + 1) == Some(&'\'');
                if !char_lit { in_str = !in_str; }
                out.push_str("&amp;quot;");
            }
            '\\' if in_str => {
                out.push('\\');
                // (An escaped character, `\"`, doesn't end the literal.)
                if let Some(&next) = chars.get(i + 1) {
                    match next {
                        '"' => out.push_str("&amp;quot;"),
                        '&' => out.push_str("&amp;amp;"),
                        '<' => out.push_str("&amp;lt;"),
                        '>' => out.push_str("&amp;gt;"),
                        other => out.push(other),
                    }
                    i += 1;
                }
            }
            ' ' if in_str => {
                let run = chars[i..].iter().take_while(|&&c| c == ' ').count();
                if run > 1 {
                    for _ in 0..run { out.push_str("&amp;nbsp;"); }
                } else {
                    out.push(' ');
                }
                i += run;
                continue;
            }
            other => out.push(other),
        }
        i += 1;
    }
    out
}

/// A text as `data-tooltip-text` holds it.
pub(crate) fn attribute(raw: &str) -> String {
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
    format!("{indent}{out}")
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

    // bkfix3 (m_01): a run of spaces in a string literal survives HTML's
    // whitespace collapsing; spaces in code outside literals don't change.
    #[test]
    fn literal_space_runs_are_non_breaking() {
        let nb = "&amp;nbsp;";
        let q = "&amp;quot;";
        assert_eq!(escape_tooltip_name("\"   \""), format!("{q}{nb}{nb}{nb}{q}"));
        assert_eq!(escape_tooltip_name("\"a b\""), format!("{q}a b{q}"));
        assert_eq!(escape_tooltip_name("f(a,  b)"), "f(a,  b)");
        assert_eq!(escape_tooltip_name("\"x\\\"  y\""), format!("{q}x\\{q}{nb}{nb}y{q}"));
        assert_eq!(escape_tooltip_name("'\"'  == c"), format!("'{q}'  == c"));
        assert_eq!(escape_tooltip_name("a < b && c"), "a &amp;lt; b &amp;amp;&amp;amp; c");
    }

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
        assert_eq!(attribute("a shared reference to &lt;T&gt;"), "A shared reference to &lt;T&gt;");
        assert_eq!(attribute(&format!("{x} is moved")), format!("{x} is moved"));
    }
}
