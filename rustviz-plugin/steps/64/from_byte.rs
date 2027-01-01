#![allow(unused)]

fn first_byte(text: &str) -> &str {
    &text[..1]
}

fn main() {
    let line = String::from("hello world");
    let offset = 6;
    let initial = first_byte(&line[offset..]);
    println!("{initial}");
    let owned = line;
}
