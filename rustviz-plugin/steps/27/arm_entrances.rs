#![allow(unused)]

fn last(c: bool, mut x: String) {
    let r = &x;
    match c {
        false => take(x),
        _ => show(r),
    }
}

fn first(n: u8, mut x: String) {
    let r = &x;
    match n {
        1 => show(r),
        0 => (),
        _ => (),
    }
    take(x);
}

fn show(s: &String) {}
fn take(s: String) {}
