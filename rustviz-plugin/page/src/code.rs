//! The source as the code panel shows it: its lines, and the words in them
//! that stand for a column or a function. The panel's markup is printed
//! from this once (`CodeLines::panels`).
use crate::syntax::{escape, Syntax};
use std::collections::BTreeMap;

/// A private-use character that a name can carry while the page is made:
/// invisible in the output, which drops it.
pub const SCOPE_MARK: char = '\u{E000}';

/// `s` with the `SCOPE_MARK`s (see above) removed: what is shown.
pub fn display_text(s: &str) -> String {
    s.replace(SCOPE_MARK, "")
}

/// A name in the code that is colored, and lights up its column.
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    /// Where it is in its line, in bytes.
    pub from: usize,
    pub to: usize,
    pub hash: u64,
    pub function: bool,
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct Line {
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(serde::Serialize, Clone, Debug, Default)]
pub struct CodeLines(pub BTreeMap<usize, Line>);

impl CodeLines {
    pub fn new(source: &BTreeMap<usize, String>) -> Self {
        CodeLines(
            source
                .iter()
                .map(|(&row, text)| {
                    (
                        row,
                        Line {
                            text: text.clone(),
                            words: Vec::new(),
                        },
                    )
                })
                .collect(),
        )
    }

    /// Adds a word to its line; where it is among the line's words, or
    /// `None` if the line has it already.
    pub fn add(&mut self, row: usize, word: Word) -> Option<usize> {
        let line = self.0.get_mut(&row)?;
        if line.text.get(word.from..word.to).is_none() || line.words.contains(&word) {
            return None;
        }
        line.words.push(word);
        Some(line.words.len() - 1)
    }

    pub fn set(&mut self, row: usize, at: usize, word: Word) {
        if let Some(w) = self.0.get_mut(&row).and_then(|l| l.words.get_mut(at)) {
            *w = word;
        }
    }

    /// Give the layout the same line twice, as visible text for widths
    /// and with colours and links for the code panel.
    pub fn panels(&self, syntax: &Syntax) -> (String, String) {
        let mut plain = String::new();
        let mut markup = String::new();
        for (&row, line) in &self.0 {
            plain.push_str(&line.text);
            plain.push('\n');
            line.markup(&mut markup, Some((syntax, syntax.starts[row - 1])));
            markup.push('\n');
        }
        (plain, markup)
    }
}

impl Line {
    /// Visit the two ends of each link in source order. A shorthand
    /// field can stand for both a field and a binding. In that case
    /// the two links surround the same text. Never parse emitted XML.
    fn markup(&self, out: &mut String, syntax: Option<(&Syntax, usize)>) {
        let mut edges = Vec::with_capacity(self.words.len() * 2);
        for w in &self.words {
            if w.to > w.from {
                edges.push((w.to, None));
            }
            edges.push((w.from, Some(w)));
        }
        edges.sort_by_key(|(at, word)| (*at, word.map(|w| std::cmp::Reverse(w.to))));
        let mut previous = 0;
        let mut depth = 0;
        let write = |out: &mut String, from: usize, to: usize, depth: usize| {
            let text = &self.text[from..to];
            match syntax {
                Some((syntax, start)) if depth == 0 => syntax.paint(out, start + from, text),
                _ => escape(out, text),
            }
        };
        for (at, word) in edges {
            if previous < at {
                write(out, previous, at, depth);
            }
            previous = at;
            if let Some(w) = word {
                let class = if w.function {
                    format!(r#"class="fn" data-hash="0" hash="{}""#, w.hash)
                } else {
                    format!(r#"data-hash="{}""#, w.hash)
                };
                out.push_str(&format!("<tspan {class}>"));
                if w.from == w.to {
                    out.push_str("</tspan>");
                } else {
                    depth += 1;
                }
            } else {
                depth -= 1;
                out.push_str("</tspan>");
            }
        }
        debug_assert_eq!(depth, 0);
        if previous < self.text.len() || self.text.is_empty() {
            write(out, previous, self.text.len(), depth);
        }
    }
}

/// XML 1.0 cannot represent all Rust string contents. Give control
/// characters their visible control picture when one exists.
pub fn xml_chars(panel: String) -> String {
    let illegal = |c: char| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
    if !panel.contains(illegal) {
        return panel;
    }
    panel
        .chars()
        .map(|c| match c {
            c if !illegal(c) => c,
            c if c < ' ' => char::from_u32(0x2400 + c as u32).unwrap_or('\u{FFFD}'),
            _ => '\u{FFFD}',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, words: &[(usize, usize, u64, bool)]) -> String {
        let mut out = String::new();
        Line {
            text: text.to_owned(),
            words: words
                .iter()
                .map(|&(from, to, hash, function)| Word {
                    from,
                    to,
                    hash,
                    function,
                })
                .collect(),
        }
        .markup(&mut out, None);
        out
    }

    #[test]
    fn words_are_wrapped_where_they_stand() {
        assert_eq!(
            line("let a = b < c;", &[(4, 5, 1, false), (8, 9, 2, false)]),
            "let <tspan data-hash=\"1\">a</tspan> = <tspan data-hash=\"2\">b</tspan> &lt; c;"
        );
        assert_eq!(line("f(x)", &[(2, 3, 4, false), (0, 1, 3, true)]),
            "<tspan class=\"fn\" data-hash=\"0\" hash=\"3\">f</tspan>(<tspan data-hash=\"4\">x</tspan>)");
        assert_eq!(
            line("[1, x]", &[(4, 5, 7, false)]),
            "[1, <tspan data-hash=\"7\">x</tspan>]"
        );
    }

    #[test]
    fn a_word_is_added_once() {
        let mut lines = CodeLines::new(&BTreeMap::from([(1, "x + x".to_owned())]));
        let word = |from| Word {
            from,
            to: from + 1,
            hash: 1,
            function: false,
        };
        assert_eq!(
            (
                lines.add(1, word(0)),
                lines.add(1, word(0)),
                lines.add(1, word(4)),
                lines.add(2, word(0))
            ),
            (Some(0), None, Some(1), None)
        );
    }
}
