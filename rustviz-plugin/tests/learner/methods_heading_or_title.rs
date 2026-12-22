struct Document {
    lines: Vec<String>,
    title: String,
}
impl Document {
    fn heading(&self) -> &str {
        for line in &self.lines {
            if line.starts_with('#') {
                return line;
            }
        }
        &self.title
    }
    fn title_mut(&mut self) -> &mut String {
        &mut self.title
    }
}
fn main() {
    let mut doc = Document { lines: vec![String::from("text")], title: String::from("Notes") };
    let title = doc.title_mut();
    title.push_str(" 2026");
    let heading = doc.heading();
    println!("{heading}");
    doc.lines.clear();
}
