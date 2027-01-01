#![allow(unused)]

fn here(c: bool, mut x: String) {
    let r = &x;
    if c { read(r); }
}

fn two(c: bool, a: String, b: String) {
    let r;
    if c { r = &a; } else { r = &b; }
    read(r);
}

fn bridge(c: bool, mut a: String, b: String) {
    let p = &a;
    let r;
    if c {
        r = p;
    } else {
        r = &b;
        a = String::new();
    }
    read(r);
}

fn read(r: &String) {}
