#![allow(unused)]

fn one(c: bool, mut x: String) {
    let r = &x;
    let q = r;
    if c {
        pair(r, q);
    }
    x.push_str(".");
}

fn both(c: bool, mut x: String) {
    let r = &x;
    let q = &x;
    if c {
        pair(r, q);
    }
    x.push_str(".");
}

fn pair(s: &String, t: &String) {}
