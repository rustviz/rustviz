#![allow(unused)]

fn picked(c: bool, mut a: String, mut b: String) {
    let r = if c {
        &a
    } else {
        &b
    };
    show(r);
}

fn flipped(c: bool, mut a: String, mut b: String) {
    let r: &String = if c { &b } else { &a };
    show(r);
}

fn show(text: &String) {}
