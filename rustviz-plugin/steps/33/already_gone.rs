#![allow(unused)]
fn take(s: String) {}

fn after(s: String) {
    take(s);
    match s { _ => () }
}

fn sometimes(c: bool, s: String) {
    if c {
        take(s);
    }
    match s {
        _ => (),
    }
}

fn full(s: String) {
    match s { _ => () }
}
