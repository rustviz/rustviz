struct TextStats {
    lines: usize,
    words: usize,
    letters: usize,
}

impl TextStats {
    fn from_text(text: &str) -> TextStats {
        let mut stats = TextStats {
            lines: 0,
            words: 0,
            letters: 0,
        };
        for line in text.lines() {
            stats.lines += 1;
            for word in line.split_whitespace() {
                stats.words += 1;
                stats.letters += word.chars().count();
            }
        }
        stats
    }
}

fn main() {
    let text = String::from("one two\nthree four five");
    let stats = TextStats::from_text(&text);
    println!("{} lines", stats.lines);
    println!("{} words, {} letters", stats.words, stats.letters);
}
