#![allow(unused)]

fn part(s: &str, lo: usize, hi: usize) -> &str {
    &s[lo..hi]
}

fn main() {
    let text = String::from("hello world");
    let view = &text[..];
    let word = part(view, 6, 11);
    let same = &word[..];
    println!("{same}");
    let owned = text;
}
