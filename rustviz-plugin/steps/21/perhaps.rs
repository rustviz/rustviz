#![allow(unused)]
fn take(s: String) {}

fn perhaps(c: bool, s: String) {
    if c {
        take(s);
    }
    ()
}

fn constant(s: String) {
    if false { take(s); }
    ()
}
