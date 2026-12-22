struct Page {
    text: String,
    note: Option<String>,
}
impl Page {
    fn annotate(&mut self, extra: &str) -> usize {
        let note = self.note.as_mut();
        if let Some(n) = note {
            n.push_str(extra);
            return n.len();
        }
        self.text.push_str(extra);
        self.text.len()
    }
}
fn main() {
    let mut page = Page { text: String::from("a"), note: None };
    let size = page.annotate("bc");
    page.note = Some(String::from("todo: "));
    let bigger = page.annotate("check");
    println!("{size} {bigger} {}", page.text);
}
