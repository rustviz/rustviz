#![allow(unused)]

fn one(a: String, b: String, c: bool) {
    let r;
    r = if c {
        &a
    } else {
        &b
    };
    show(r);
}

fn two(a: String, b: String, c: bool) {
    let r;
    if c {
        r = &a;
    } else {
        r = &b;
    }
    show(r);
}

fn show(text: &String) {}
