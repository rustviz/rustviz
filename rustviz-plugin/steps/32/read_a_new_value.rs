#![allow(unused)]
enum Book {
    Missing,
    Blank,
    Title(String),
}
fn book(s: String) -> Book { Book::Title(s) }
fn take(s: String) {}

fn check(s: String, t: String) {
    match book(s) {
        Book::Missing => { let b = t; }
        Book::Blank => take(t),
        _ => (),
    }
}
