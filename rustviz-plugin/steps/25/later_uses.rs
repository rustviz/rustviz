#![allow(unused)]
fn show(s: &String) {}
fn change(s: &mut String) {}
fn take(s: String) {}

fn replace(n: i32, mut s: String, t: String) {
    match n {
        0 => take(s),
        1 => show(&s),
        _ => change(&mut s),
    }
    s = t;
    show(&s);
}

fn from_either(b: bool, x: String, y: String) -> String {
    let mut z = if b { x } else { y };
    z.push_str("!");
    z
}
