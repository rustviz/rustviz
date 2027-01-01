#![allow(unused)]

fn inside(c: bool, d: bool, mut x: String) {
    let r = &x;
    if c {
        if d {
            show(r);
        }
    }
    x.push_str("!");
}

fn keep(c: bool, d: bool, a: String, b: String) {
    let mut x = if c { a } else { b };
    let r = &x;
    if d {
        show(r);
    }
}

fn show(s: &String) {}
