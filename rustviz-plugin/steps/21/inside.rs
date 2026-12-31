#![allow(unused)]
fn take(s: String) {}

fn nested(a: bool, b: bool, x: String, y: String) {
    if a {
        if b {
            take(x);
        } else {
            take(y);
        }
    }
    ()
}

fn either(a: bool, b: bool, s: String) {
    if a {
        take(s);
    } else if b {
        take(s);
    }
    ()
}
