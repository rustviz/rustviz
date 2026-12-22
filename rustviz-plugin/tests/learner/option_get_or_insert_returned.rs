struct Page {
    cache: Option<String>,
}
impl Page {
    fn render(&mut self, name: &str) -> &mut String {
        let html = self.cache.get_or_insert_with(|| format!("<p>{name}</p>"));
        html.push('\n');
        html
    }
}
fn main() {
    let mut page = Page { cache: None };
    let name = String::from("Eva");
    page.render(&name).push_str("bye");
    println!("{:?}", page.cache);
}
