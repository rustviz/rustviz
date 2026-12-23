//! Lightweight Rust syntax highlighter for the code panel.
//!
//! The plugin's annotation pass injects `<tspan data-hash="…">name</tspan>`
//! wrappers around variable identifiers so the renderer can color them
//! and the helpers JS can highlight them on hover. By the time the
//! code panel emits a line, those wrappers are already present and the
//! rest of the line is HTML-escaped (`&amp;`, `&lt;`, `&gt;`).
//!
//! [`highlight`] wraps three additional token kinds in new `<tspan>`s and
//! passes the existing `<tspan …>…</tspan>` regions through verbatim:
//!
//! - **Keywords** (`let`, `fn`, `mut`, …) get `class="kw"` (rendered
//!   bold by the templates' CSS).
//! - **Line comments** (`// …`) and **block comments** (`/* … */`) get
//!   `class="comment"` (dark gray italic).
//! - **String literals** (`"…"`, `r"…"`, `b"…"`, `r#"…"#`, …) get
//!   `class="string"` (navy), their prefix included.
//!
//! Where a comment or a string starts and ends is rustc's own lexer's
//! answer, on the whole panel's text without its markup. (Reading one
//! annotated line at a time took the quote that ends a string begun on an
//! earlier line, or the one in `'"'`, for the start of a string, and went on
//! into the markup: broken XML, an error where a page loads the SVG as
//! a file, as mdBook's do.)
//! Number / char literals aren't styled (intentionally — too noisy on
//! teaching snippets that are mostly numeric examples).

use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind};
use std::ops::Range;

/// Reserved words plus contextual keywords. Picked to match what
/// `rustc_lexer` treats as a keyword token, minus the truly obscure
/// reserved-but-unused identifiers — dropping `become`, `priv`, etc.
/// keeps the bold-set close to what users actually see in modern Rust.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn",
    "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "Self", "self", "static", "struct", "super", "trait", "true", "type",
    "union", "unsafe", "use", "where", "while",
];

#[derive(Clone, Copy, PartialEq)]
enum Class { Comment, Str }

impl Class {
    fn open(self) -> &'static str {
        match self {
            Class::Comment => "<tspan class=\"comment\">",
            Class::Str => "<tspan class=\"string\">",
        }
    }
}

/// Wrap the keywords, comments and string literals of the panel's lines in
/// classed `<tspan>`s, leaving their existing `<tspan data-hash="…">` and
/// `<tspan class="fn" …>` wrappers untouched.
pub fn highlight(lines: &[String]) -> Vec<String> {
    let mut text = String::new();
    let starts: Vec<usize> = lines.iter().map(|line| {
        let start = text.len();
        push_plain(&mut text, line);
        text.push('\n');
        start
    }).collect();
    let spans = classes(&text);
    lines.iter().zip(starts).map(|(line, start)| highlight_line(line, start, &spans)).collect()
}

/// The comments and string literals of `text`, in order.
fn classes(text: &str) -> Vec<(Range<usize>, Class)> {
    let mut at = 0;
    tokenize(text, FrontmatterAllowed::No).filter_map(|token| {
        let start = at;
        at += token.len as usize;
        match token.kind {
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => Some((start..at, Class::Comment)),
            TokenKind::Literal { kind, suffix_start } if matches!(kind,
                LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. }
                    | LiteralKind::RawStr { .. } | LiteralKind::RawByteStr { .. } | LiteralKind::RawCStr { .. }) =>
                Some((start..start + suffix_start as usize, Class::Str)),
            _ => None,
        }
    }).collect()
}

/// The next piece of an annotated line: a whole `<tspan …>…</tspan>`, an
/// entity, or one character. The annotation pass only emits flat tspans.
fn piece(line: &str) -> &str {
    let end = if line.starts_with("<tspan") { find_close_tspan(line) }
        else if line.starts_with('&') { line.find(';').map(|i| i + 1) }
        else { None };
    &line[..end.unwrap_or_else(|| line.chars().next().map_or(0, char::len_utf8))]
}

/// `annotated` as the student wrote it: no markup, `&lt;` as `<`.
fn push_plain(out: &mut String, mut annotated: &str) {
    while !annotated.is_empty() {
        // (Up to the next markup it is the text itself.)
        let plain = annotated.find(['<', '&']).unwrap_or(annotated.len());
        if plain > 0 {
            out.push_str(&annotated[..plain]);
            annotated = &annotated[plain..];
            continue;
        }
        let p = piece(annotated);
        match p {
            "&amp;" => out.push('&'),
            "&lt;" => out.push('<'),
            "&gt;" => out.push('>'),
            _ if p.starts_with("<tspan") => {
                let (from, to) = (p.find('>').unwrap_or(0) + 1, p.len() - "</tspan>".len());
                push_plain(out, &p[from..to]);
            }
            _ => out.push_str(p),
        }
        annotated = &annotated[p.len()..];
    }
}

fn plain_len(annotated: &str) -> usize {
    if !annotated.contains(['<', '&']) { return annotated.len(); }
    let mut plain = String::new();
    push_plain(&mut plain, annotated);
    plain.len()
}

/// One line, whose text starts at `at` in the text `spans` index.
fn highlight_line(line: &str, mut at: usize, spans: &[(Range<usize>, Class)]) -> String {
    let mut out = String::with_capacity(line.len() + 32);
    let mut rest = line;
    // (An empty line inside a block comment keeps its empty span.)
    if rest.is_empty() && spans.iter().any(|(r, c)| *c == Class::Comment && r.start < at && at < r.end) {
        return format!("{}</tspan>", Class::Comment.open());
    }
    let first = spans.partition_point(|(r, _)| r.end <= at);
    let mut spans = spans[first..].iter().peekable();
    while !rest.is_empty() {
        while spans.next_if(|(r, _)| r.end <= at).is_some() {}
        if let Some((range, class)) = spans.peek().filter(|(r, _)| r.contains(&at)) {
            // The part of the comment or literal on this line.
            let mut len = 0;
            while at < range.end && len < rest.len() {
                let p = piece(&rest[len..]);
                at += plain_len(p);
                len += p.len();
            }
            emit(&mut out, &rest[..len], *class);
            rest = &rest[len..];
            continue;
        }
        let len = if rest.starts_with(is_ident_start) {
            // Char-wise: an identifier can contain non-ASCII letters
            // (`größe`), and a keyword's letters inside one (`fürfn`)
            // aren't a keyword (#1160).
            let len = rest.find(|c| !is_ident_continue(c)).unwrap_or(rest.len());
            if KEYWORDS.contains(&&rest[..len]) {
                out.push_str("<tspan class=\"kw\">");
                out.push_str(&rest[..len]);
                out.push_str("</tspan>");
            } else {
                out.push_str(&rest[..len]);
            }
            at += len;
            len
        } else {
            let p = piece(rest);
            out.push_str(p);
            at += plain_len(p);
            p.len()
        };
        rest = &rest[len..];
    }
    out
}

// The spans stay flat: a variable captured by a format string has its own
// colour, and the literal around it keeps the string colour.
fn emit(out: &mut String, mut source: &str, class: Class) {
    if class == Class::Str {
        while let Some(pos) = source.find("<tspan data-hash=") {
            let Some(len) = find_close_tspan(&source[pos..]) else { break };
            if pos > 0 {
                out.push_str(class.open());
                out.push_str(&source[..pos]);
                out.push_str("</tspan>");
            }
            out.push_str(&source[pos..pos + len]);
            source = &source[pos + len..];
        }
        if source.is_empty() { return; }
    }
    out.push_str(class.open());
    out.push_str(source);
    out.push_str("</tspan>");
}

/// Given a slice starting with `<tspan`, find the byte offset *past*
/// the matching `</tspan>`. Returns None on malformed input.
fn find_close_tspan(s: &str) -> Option<usize> {
    // Find the end of the open tag.
    let open_end = s.find('>')?;
    // Then the close tag.
    let close = s[open_end + 1..].find("</tspan>")?;
    Some(open_end + 1 + close + "</tspan>".len())
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hl(line: &str) -> String {
        highlight(&[line.to_owned()]).remove(0)
    }
    fn hl_lines(text: &str) -> Vec<String> {
        highlight(&text.lines().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn keywords_get_classed_spans() {
        let h = hl("let x = 5;");
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"), "got: {}", h);
    }

    #[test]
    fn keyword_letters_inside_a_non_ascii_identifier_are_not_a_keyword() {
        // `ü` used to end the ASCII-only identifier scan, so the `fn`
        // after it was classed as a keyword (#1160).
        assert_eq!(hl("let fürfn = 1;"), "<tspan class=\"kw\">let</tspan> fürfn = 1;");
        assert_eq!(hl("let größe = 2;"), "<tspan class=\"kw\">let</tspan> größe = 2;");
    }

    #[test]
    fn non_keyword_identifier_is_left_alone() {
        let h = hl("foo(bar);");
        assert!(!h.contains("class=\"kw\""), "got: {}", h);
        assert!(h.contains("foo(bar);"));
    }

    #[test]
    fn line_comment_to_eol() {
        let h = hl("let x = 5; // a note");
        assert!(h.contains("<tspan class=\"comment\">// a note</tspan>"));
        // The `let` before the comment should still be a kw.
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    }

    #[test]
    fn string_literal_classed() {
        let h = hl(r#"let s = "hello";"#);
        assert!(h.contains("<tspan class=\"string\">\"hello\"</tspan>"));
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    }

    #[test]
    fn escaped_quote_inside_string_does_not_terminate() {
        let h = hl(r#"let s = "a\"b";"#);
        assert!(h.contains(r#"<tspan class="string">"a\"b"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn existing_annotation_tspan_passes_through() {
        let line = r#"let <tspan data-hash="3">x</tspan> = 5;"#;
        let h = hl(line);
        assert!(h.contains(r#"<tspan data-hash="3">x</tspan>"#));
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    }

    #[test]
    fn keyword_substring_inside_identifier_is_not_classed() {
        let h = hl("let_var = 5;");
        assert!(!h.contains("class=\"kw\""), "got: {}", h);
    }

    #[test]
    fn block_comment_single_line() {
        let h = hl("let /* note */ x = 5;");
        assert!(h.contains(r#"<tspan class="comment">/* note */</tspan>"#));
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    }

    #[test]
    fn html_entities_in_unannotated_text_pass_through() {
        let h = hl("let r = &amp;x;");
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
        assert!(h.contains("&amp;x;"));
        assert!(!h.contains("class=\"kw\">amp"));
    }

    // --- Multi-line block comments ---

    #[test]
    fn a_block_comment_goes_on_over_lines() {
        let h = hl_lines("let x = 5; /* start\n    middle line\n\nend */ let y = 6;");
        assert_eq!(h, [
            r#"<tspan class="kw">let</tspan> x = 5; <tspan class="comment">/* start</tspan>"#,
            r#"<tspan class="comment">    middle line</tspan>"#,
            r#"<tspan class="comment"></tspan>"#,
            r#"<tspan class="comment">end */</tspan> <tspan class="kw">let</tspan> y = 6;"#,
        ]);
        // Rust's block comments nest.
        assert_eq!(hl("/* a /* b */ let */ let"), r#"<tspan class="comment">/* a /* b */ let */</tspan> <tspan class="kw">let</tspan>"#);
    }

    // --- Quotes that open no string (broken XML before) ---

    #[test]
    fn a_string_goes_on_over_lines() {
        let h = hl_lines("let s = \"a \\\n  let b\"; let <tspan data-hash=\"1\">t</tspan> = 1;");
        assert_eq!(h, [
            "<tspan class=\"kw\">let</tspan> s = <tspan class=\"string\">\"a \\</tspan>",
            "<tspan class=\"string\">  let b\"</tspan>; <tspan class=\"kw\">let</tspan> <tspan data-hash=\"1\">t</tspan> = 1;",
        ]);
    }

    #[test]
    fn a_quote_character_opens_no_string() {
        for quote in ["'\"'", "b'\"'", "'\\\"'"] {
            let line = format!("f({quote}, <tspan data-hash=\"1\">t</tspan>);");
            assert_eq!(hl(&line), line);
        }
    }

    #[test]
    fn a_variable_in_a_format_string_keeps_its_own_span() {
        assert_eq!(hl(r#""a {<tspan data-hash="1">t</tspan>}";"#),
            r#"<tspan class="string">"a {</tspan><tspan data-hash="1">t</tspan><tspan class="string">}"</tspan>;"#);
    }

    #[test]
    fn escaped_text_is_read_as_written() {
        assert_eq!(hl(r#"a &lt; b &amp;&amp; "&lt;\"&gt;" // &amp;"#),
            r#"a &lt; b &amp;&amp; <tspan class="string">"&lt;\"&gt;"</tspan> <tspan class="comment">// &amp;</tspan>"#);
    }

    // --- Prefixed string literals ---

    #[test]
    fn raw_string_prefix_classed_with_prefix() {
        let h = hl(r#"let s = r"hello";"#);
        assert!(h.contains(r#"<tspan class="string">r"hello"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn byte_string_prefix_classed_with_prefix() {
        let h = hl(r#"let s = b"hi";"#);
        assert!(h.contains(r#"<tspan class="string">b"hi"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn byte_raw_string_prefix_classed() {
        let h = hl(r#"let s = br"x";"#);
        assert!(h.contains(r#"<tspan class="string">br"x"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn c_string_prefix_classed() {
        let h = hl(r#"let s = c"x";"#);
        assert!(h.contains(r#"<tspan class="string">c"x"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn raw_string_with_hashes_classed() {
        // r#"a"b"# — embedded `"` doesn't terminate.
        let h = hl(r##"let s = r#"a"b"#;"##);
        assert!(h.contains(r##"<tspan class="string">r#"a"b"#</tspan>"##), "got: {}", h);
    }

    #[test]
    fn raw_string_inside_does_not_apply_backslash_escape() {
        // In r"a\", the backslash is literal: the string ends at the next `"`.
        let h = hl(r#"let s = r"a\";"#);
        assert!(h.contains(r#"<tspan class="string">r"a\"</tspan>"#), "got: {}", h);
    }

    #[test]
    fn lone_r_identifier_is_not_treated_as_string_prefix() {
        // `r` followed by a non-quote char must stay a plain identifier.
        let h = hl("let r = 5;");
        assert!(!h.contains("class=\"string\""), "got: {}", h);
        assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    }

    #[test]
    fn identifier_starting_with_r_is_not_a_prefix() {
        // `range` shouldn't be split into `r` + `ange`.
        let h = hl("let range = 0..10;");
        assert!(!h.contains("class=\"string\""));
        assert!(h.contains("range"));
    }
}
