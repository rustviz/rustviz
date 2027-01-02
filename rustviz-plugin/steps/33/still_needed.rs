#![allow(unused)]
fn take(s: String) {}

fn before(mut s: String) {
    let r = &s;
    match r { _ => () }
    take(s);
}

fn sometimes(c: bool, mut s: String) {
    let r = &s;
    if c {
        match r { _ => () }
    }
    take(s);
}
