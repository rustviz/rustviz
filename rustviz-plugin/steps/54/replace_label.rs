#![allow(unused)]

fn label(s: &mut String) -> &mut String {
    &mut *s
}

fn main() {
    let mut text = String::from("north");
    let r = label(&mut text);
    let next = r;
    *next = String::from("south");
    println!("{text}");
}
