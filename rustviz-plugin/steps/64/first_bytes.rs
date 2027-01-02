#![allow(unused)]

fn prefix(text: &str, limit: usize) -> &str {
    &text[..limit]
}

fn main() {
    let text = String::from("hello world");
    let word = prefix(&text, 5);
    println!("{word}");
    let owned = text;
}
