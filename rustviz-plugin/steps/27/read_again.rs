#![allow(unused)]

fn fresh(c: bool, mut x: String) {
    let r = &x;
    let q = &x;
    if c {
        show(r);
    }
    show(q);
}

fn copied(c: bool, mut x: String) {
    let r = &x;
    let q = r;
    if c {
        show(r);
    }
    show(q);
}

fn show(s: &String) {}
