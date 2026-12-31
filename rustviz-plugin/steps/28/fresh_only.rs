#![allow(unused)]

fn fresh(c: bool, mut a: String, mut b: String) {
    let r;
    if c { r = &a; } else { r = &b; }
    show(r);
}

fn earlier(c: bool, mut a: String, mut b: String) {
    let p = &a;
    let r;
    if c {
        r = p;
    } else {
        r = &b;
        a = String::new();
    }
    show(r);
}

fn later(c: bool, mut a: String, mut b: String) {
    let r;
    if c { r = &b; } else { r = &a; }
    show(r);
}

fn show(text: &String) {}
