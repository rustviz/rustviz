#![allow(unused)]

fn echo(text: &str) -> &str {
    text
}

fn main() {
    let line = String::from("hello");
    let word = echo(&line[..]);
    println!("{word}");
    let whole = line;
}
