#![allow(unused)]

fn first(c: bool, mut a: String, mut b: String) {
    let r;
    r = if c {
        &a
    } else {
        &b
    };
    show(r);
}

fn show(text: &String) {}
