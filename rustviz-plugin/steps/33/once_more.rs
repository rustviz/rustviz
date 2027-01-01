#![allow(unused)]
fn take(s: String) {}

fn fill(c: bool, mut s: String, t: String) {
    if c {
        take(s);
    }
    match s {
        _ => {
            s = t;
        }
    }
    take(s);
}
