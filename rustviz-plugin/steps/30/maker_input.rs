#![allow(unused)]
fn take(s: String) {}
fn keep(s: String) -> String { s }

fn make(c: bool, x: String) {
    take(if c {
        keep(x)
    } else {
        String::from("new")
    });
}
