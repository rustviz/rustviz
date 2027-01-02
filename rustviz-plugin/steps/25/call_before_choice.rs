#![allow(unused)]
fn ready(text: &String) -> bool { true }
fn change(text: &mut String) {}
fn take(text: String) {}

fn before(mut s: String) {
    if ready(&s) {
        change(&mut s);
    } else {
        take(s);
    }
}

fn empty(mut s: String) {
    match s.len() {
        0 => s.push_str("hello"),
        _ => s.push_str("!"),
    }
    take(s);
}
