#![allow(unused)]
fn take(s: String) {}

fn several(a: bool, b: bool, c: bool, s: String) {
    if a {
        take(s);
    } else if b {
        take(s);
    } else if c {
        take(s);
    }
    ()
}

fn missing(c: bool, x: String) {
    let s: String;
    if c {
        s = x;
        take(s);
    }
    ()
}

fn gone(c: bool, s: String) {
    if c {
        take(s);
    } else {
        take(s);
    }
    ()
}
