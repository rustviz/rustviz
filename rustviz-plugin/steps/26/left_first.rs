#![allow(unused)]

fn on_left(c: bool, mut x: String) {
    let r = &x;
    if c {
        take(x);
    } else {
        show(r);
    }
}

fn take(x: String) {}
fn show(r: &String) {}
