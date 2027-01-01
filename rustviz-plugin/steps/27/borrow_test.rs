#![allow(unused)]

fn above(mut x: String) {
    let r = &x;
    if ready(r) {
        show(r);
    }
    x.push_str("!");
}

fn again(mut x: String) {
    let r = &x;
    if let true = ready(r) {
        x.push_str("!");
    }
}

fn ready(s: &String) -> bool { true }
fn show(s: &String) {}
