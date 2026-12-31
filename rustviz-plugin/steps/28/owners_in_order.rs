#![allow(unused)]

fn order(c: bool, mut a: String, mut b: String) {
    let r: &String;
    if c {
        r = &b;
    } else {
        r = &a;
    }
    show(
        r,
    );
}

fn together(c: bool, mut a: String, mut b: String) {
    let r;
    if c { r = &a; } else { r = &b; } show(r);
}

fn show(text: &String) {}
