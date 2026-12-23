struct Document {
    name: String,
    pages: Vec<String>,
}

fn rename(document: &mut Document, new_name: String) -> String {
    let old_name = document.name.clone();
    document.name = new_name;
    old_name
}

fn add_page(document: &mut Document, text: &str) {
    document.pages.push(text.to_string());
}

fn main() {
    let mut document = Document { name: String::from("draft"), pages: Vec::new() };
    add_page(&mut document, "Chapter one");
    add_page(&mut document, "Chapter two");

    let new_name = String::from("novel");
    let old_name = rename(&mut document, new_name);
    println!("{} is now {}", old_name, document.name);
    println!("It has {} pages", document.pages.len());
}
