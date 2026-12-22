//! The source as the code panel shows it: its lines, and the words in them
//! that stand for a column or a function. The panel's markup is printed
//! from this once (`CodeLines::markup`).
use std::collections::BTreeMap;

/// A name in the code that is colored, and lights up its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Word {
    /// Where it is in its line, in bytes.
    pub from: usize,
    pub to: usize,
    pub hash: u64,
    pub function: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CodeLines(pub BTreeMap<usize, Line>);

impl CodeLines {
    pub(crate) fn new(source: &BTreeMap<usize, String>) -> Self {
        CodeLines(source.iter().map(|(&row, text)| (row, Line { text: text.clone(), words: Vec::new() })).collect())
    }

    /// Adds a word to its line; where it is among the line's words, or
    /// `None` if the line has it already.
    pub(crate) fn add(&mut self, row: usize, word: Word) -> Option<usize> {
        let line = self.0.get_mut(&row)?;
        if line.text.get(word.from..word.to).is_none() || line.words.contains(&word) { return None; }
        line.words.push(word);
        Some(line.words.len() - 1)
    }

    pub(crate) fn set(&mut self, row: usize, at: usize, word: Word) {
        if let Some(w) = self.0.get_mut(&row).and_then(|l| l.words.get_mut(at)) { *w = word; }
    }

    /// The lines with their words in `<tspan>`s, escaped.
    pub(crate) fn markup(&self) -> String {
        let mut out = String::new();
        for line in self.0.values() {
            line.markup(&mut out);
            out.push('\n');
        }
        out
    }
}

impl Line {
    fn markup(&self, out: &mut String) {
        // Each word's ends, in turn. (Several can be at one place: a word
        // inside a longer one, one that starts where another stops.)
        let mut next = vec![0; self.words.len()];
        let mut tags = |at: usize, out: &mut String| loop {
            let mut found = false;
            for (w, next) in self.words.iter().zip(&mut next) {
                match *next {
                    0 if w.from == at => {
                        let class = if w.function { format!("class=\"fn\" data-hash=\"0\" hash=\"{}\"", w.hash) } else { format!("data-hash=\"{}\"", w.hash) };
                        out.push_str(&format!("<tspan {class}>"));
                    }
                    1 if w.to == at => out.push_str("</tspan>"),
                    _ => continue,
                }
                *next += 1;
                found = true;
            }
            if !found { break; }
        };
        for (at, c) in self.text.char_indices() {
            tags(at, out);
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
        tags(self.text.len(), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, words: &[(usize, usize, u64, bool)]) -> String {
        let mut out = String::new();
        Line { text: text.to_owned(), words: words.iter().map(|&(from, to, hash, function)| Word { from, to, hash, function }).collect() }.markup(&mut out);
        out
    }

    #[test]
    fn words_are_wrapped_where_they_stand() {
        assert_eq!(line("let a = b < c;", &[(4, 5, 1, false), (8, 9, 2, false)]),
            "let <tspan data-hash=\"1\">a</tspan> = <tspan data-hash=\"2\">b</tspan> &lt; c;");
        assert_eq!(line("f(x)", &[(2, 3, 4, false), (0, 1, 3, true)]),
            "<tspan class=\"fn\" data-hash=\"0\" hash=\"3\">f</tspan>(<tspan data-hash=\"4\">x</tspan>)");
        assert_eq!(line("[1, x]", &[(4, 5, 7, false)]), "[1, <tspan data-hash=\"7\">x</tspan>]");
    }

    #[test]
    fn a_word_is_added_once() {
        let mut lines = CodeLines::new(&BTreeMap::from([(1, "x + x".to_owned())]));
        let word = |from| Word { from, to: from + 1, hash: 1, function: false };
        assert_eq!((lines.add(1, word(0)), lines.add(1, word(0)), lines.add(1, word(4)), lines.add(2, word(0))), (Some(0), None, Some(1), None));
    }
}
