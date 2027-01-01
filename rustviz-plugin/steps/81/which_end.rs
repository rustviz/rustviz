#![allow(unused)]
fn title() -> String { String::from("Rust") }
fn find(name: &String, old: bool) -> Option<String> { None }
fn read(name: &String) {}

fn before_else(c: bool) {
    if let None = find(&title(), c && title().is_empty()) {
        read(&title());
    } else {
        read(&title());
    }
}

fn after_match(c: bool) {
    match find(&title(), c || title().is_empty()) {
        None => read(&title()),
        _ => (),
    }
}
