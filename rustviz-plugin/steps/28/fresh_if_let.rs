#![allow(unused)]

fn matched(c: bool, a: String, mut b: String) {
    let r;
    if let false = c {
        take(b);
        r = &a
    } else {
        r = &b
    }
    show(r)
}

fn show(s: &String) {}
fn take(s: String) {}
