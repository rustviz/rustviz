#![allow(unused)]
fn take(s: String) {}

fn maybe(c: bool, x: String) {
    let s: String;
    if c {
        s = x;
    }
    ()
}

fn both(c: bool, x: String, y: String) {
    let s: String;
    if c {
        s = x;
    } else {
        s = y;
    }
    take(s);
}

fn restore(c: bool, mut s: String, x: String) {
    if c {
        take(s);
    }
    s = x;
    take(s);
}
