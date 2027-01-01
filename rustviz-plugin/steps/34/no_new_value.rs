#![allow(unused)]
fn take(s: String) {}

fn first(c: bool, d: bool, s: String) {
    if c {
        if d {}
    } else {
        take(s);
    }
}
