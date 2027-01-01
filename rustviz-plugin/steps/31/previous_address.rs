#![allow(unused)]

fn again(c: bool, a: String, b: String) {
    let mut r = &a;
    r = if c { &a } else { &b };
    show(r);
}

fn here(c: bool, a: String, b: String) {
    let r;
    r = if c { &a } else { &b };
    show(r);
}

fn earlier(c: bool, a: String, b: String) {
    let q = &a;
    let r;
    r = if c { q } else { &b };
    show(r);
}

fn show(text: &String) {}
