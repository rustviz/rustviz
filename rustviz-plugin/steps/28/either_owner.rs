#![allow(unused)]

fn either(c: bool, mut a: String, mut b: String) {
    let r;
    if c {
        r = &a;
    } else {
        r = &b;
    }
    show(r);
}

fn show(text: &String) {}
