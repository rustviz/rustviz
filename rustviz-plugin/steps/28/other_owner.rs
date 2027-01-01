#![allow(unused)]

fn other(c: bool, mut a: String, mut b: String) {
    let r;
    if c {
        r = &a;
        take(b);
    } else {
        take(a);
        r = &b;
    }
    show(r);
}

fn show(text: &String) {}
fn take(text: String) {}
