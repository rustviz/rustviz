#![allow(unused)]

fn take(s: String) {}

fn again(c: bool, a: String) {
    let mut s = a;
    take(s);
    if c {
        s = String::new();
    }
    ()
}
