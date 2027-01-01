#![allow(unused)]

fn part(s: &String, start: usize, end: usize) -> &str {
    &s[start..end]
}

fn main() {
    let s = String::from("hello world");
    let start = 6;
    let end = 11;
    let word = &s[start..end];
    println!("{word}");
    let whole = s;
}
