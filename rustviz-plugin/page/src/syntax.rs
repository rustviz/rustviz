//! Colour the unmarked parts of a source line using token ranges
//! from the checker. All offsets refer to the source before XML escaping,
//! hiding rows, inserting blanks or expanding tabs.
use serde::Serialize;
use std::ops::Range;

#[derive(Debug, Default, Serialize)]
pub struct Syntax {
    /// Start byte of each line of the source file, in order.
    pub starts: Vec<usize>,
    /// Sorted disjoint comments and string literals.
    pub spans: Vec<(Range<usize>, Class)>,
}
/// Reserved words plus contextual keywords. Picked to match what
/// `rustc_lexer` treats as a keyword token, minus the truly obscure
/// reserved-but-unused identifiers — dropping `become`, `priv`, etc.
/// keeps the bold-set close to what users actually see in modern Rust.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "Self", "self", "static", "struct", "super", "trait", "true", "type", "union",
    "unsafe", "use", "where", "while",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Class {
    Comment,
    Str,
}

impl Class {
    fn open(self) -> &'static str {
        match self {
            Class::Comment => "<tspan class=\"comment\">",
            Class::Str => "<tspan class=\"string\">",
        }
    }
}

/// Write one segment of unlinked user text. The byte range supplied
/// by the checker stays valid regardless of how much XML surrounds it.
impl Syntax {
    pub(crate) fn paint(&self, out: &mut String, mut at: usize, mut text: &str) {
        let first = self.spans.partition_point(|(r, _)| r.end <= at);
        let mut spans = self.spans[first..].iter().peekable();
        if text.is_empty()
            && spans
                .peek()
                .is_some_and(|(r, c)| *c == Class::Comment && r.start < at)
        {
            out.push_str(Class::Comment.open());
            out.push_str("</tspan>");
        }
        while !text.is_empty() {
            while spans.next_if(|(r, _)| r.end <= at).is_some() {}
            let c = text.chars().next().unwrap();
            let n = if let Some((r, class)) = spans.peek().filter(|(r, _)| r.contains(&at)) {
                let n = (r.end - at).min(text.len());
                out.push_str(class.open());
                escape(out, &text[..n]);
                out.push_str("</tspan>");
                n
            } else if c.is_alphabetic() || c == '_' {
                let len = text
                    .find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(text.len());
                let word = &text[..len];
                if KEYWORDS.contains(&word) {
                    out.push_str(r#"<tspan class="kw">"#);
                    out.push_str(word);
                    out.push_str("</tspan>");
                } else {
                    out.push_str(word);
                }
                len
            } else {
                character(out, c);
                c.len_utf8()
            };
            at += n;
            text = &text[n..];
        }
    }
}

pub(crate) fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        character(out, c)
    }
}

fn character(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        c => out.push(c),
    }
}
