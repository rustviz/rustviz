#![allow(unused)]
fn take(s: String) {}

fn later(c: bool, x: String, y: String) {
    let s;
    s = if c { x } else { y };
    take(s);
}

fn direct(c: bool, x: String, y: String) {
    let s = if c { x } else { y };
    take(s);
}
