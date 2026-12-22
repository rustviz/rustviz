struct Page {
    lines: Vec<String>,
}

impl Page {
    fn line(&mut self, text: &str) -> &mut Page {
        self.lines.push(text.to_string());
        self
    }
}

fn main() {
    let mut page = Page { lines: Vec::new() };
    page.line("Title").line("");
    for word in ["one", "two"] {
        page.line(word);
    }
    println!("{}", page.lines.len());
}
