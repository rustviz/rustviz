enum Source {
    File(String),
    Inline { text: String, line: u32 },
}
struct Token {
    from: Source,
}
impl Token {
    fn label(&self) -> &str {
        match &self.from {
            Source::File(path) => path,
            Source::Inline { text, line } if *line > 0 => text,
            Source::Inline { .. } => "inline",
        }
    }
    fn into_text(self) -> Option<String> {
        match self.from {
            Source::Inline { text, .. } => Some(text),
            Source::File(_) => None,
        }
    }
}
fn main() {
    let file = Token { from: Source::File(String::from("a.rs")) };
    let token = Token { from: Source::Inline { text: String::from("x"), line: 3 } };
    let label = token.label().to_string();
    let text = token.into_text();
    println!("{label} {text:?} {}", file.label());
}
