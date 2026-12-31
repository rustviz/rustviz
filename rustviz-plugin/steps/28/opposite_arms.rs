#![allow(unused)]

fn saved(c: bool, a: String, b: String) {
    let r = if c {
        take(a);
        &b
    } else {
        take(b);
        &a
    };
    show(r);
}

fn show(s: &String) {}
fn take(s: String) {}
