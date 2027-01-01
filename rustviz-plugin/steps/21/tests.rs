#![allow(unused)]
fn take(s: String) {}
fn positive(n: i32) -> bool { n > 0 }

fn computed(a: i32, b: i32, s: String) {
    if a + 1 > b {
        take(s);
    } else if positive(b) {
        let t = s;
    }
    ()
}

fn both_arms(c: bool, x: String) {
    if c { take(x) } else { take(x) }
}

fn empty(c: bool) {
    if c {} else {}
    if false {}
}

fn nothing() { if true {} }

fn tail(c: bool, x: String, y: String) {
    if c {
        let t = x;
        take(y)
    } else {
        let t = y;
    }
}
