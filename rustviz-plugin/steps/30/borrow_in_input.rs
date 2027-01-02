#![allow(unused)]
fn show(s: &String) {}
fn take(s: String) {}

fn last(c: bool, x: String, y: String) {
    let r = &x;
    take(if c {
        show(r);
        y
    } else {
        x
    });
}
