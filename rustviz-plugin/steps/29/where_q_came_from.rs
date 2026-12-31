#![allow(unused)]
fn copied(c: bool, x: String) {
    let r = &x;
    let q = r;
    if c {
        show(q);
    }
}

fn fresh(c: bool, x: String) {
    let r = &x;
    let q = &x;
    if c {
        show(q);
    }
}

fn show(s: &String) {}
