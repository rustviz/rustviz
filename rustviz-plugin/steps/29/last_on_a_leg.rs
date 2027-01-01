#![allow(unused)]
fn different(c: bool, x: String) {
    let r = &x;
    if c {
        r;
    } else {
        show(r);
    }
}

fn both(c: bool, x: String) {
    let r = &x;
    if c {
        r;
    } else {
        r;
    }
}

fn show(s: &String) {}
