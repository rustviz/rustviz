#![allow(unused)]

fn later(c: bool, d: bool, mut x: String) {
    let r = &x;
    if c {
        show(r);
    }
    if d {
        show(r);
    }
    take(x);
}

fn separate(c: bool, d: bool, mut x: String) {
    let r = &x;
    if c {
        x.push_str("!");
    }
    if d {
        take(x);
    }
}

fn show(s: &String) {}
fn take(s: String) {}
