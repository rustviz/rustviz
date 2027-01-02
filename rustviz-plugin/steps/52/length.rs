#![allow(unused)]

fn width(s: &str) -> usize {
    s.len()
}

fn main() {
    let s = String::from("  hi  ");
    let n = s.trim().len();
    let gone = s;
    println!("{n}");
}
