#![allow(unused)]
fn replace(c: bool, mut s: String, t: String) {
    s = if c {
        s
    } else {
        t
    };
}
