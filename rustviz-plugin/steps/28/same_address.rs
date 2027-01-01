#![allow(unused)]

fn same(c: bool, mut a: String, mut b: String) {
    let r;
    if c {
        r = &a;
    } else {
        r = &a;
    }
    show(r);
}

fn right(c: bool, mut a: String, mut b: String) {
    let r = if c { &b } else { &b };
    show(r);
}

fn show(text: &String) {}
