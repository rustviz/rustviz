#![allow(unused)]

fn text(s: &String) -> &String { s }

fn write(s: &mut String) {}

fn again(mut s: String) {
    let a = text(&s);
    let b: &str = a;
    write(&mut s);
    let c = s.as_str();
    let copy = c;
    s.push_str(&s.clone());
}
