#![allow(unused)]
fn show(s: &String) {}
fn take(s: String) {}

fn both(c: bool, mut s: String) {
    let r = &s;
    let q = r;
    if c {
        match q { _ => () }
    } else {
        match s { _ => show(r) }
    }
    take(s);
}
