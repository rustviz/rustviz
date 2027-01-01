#![allow(unused)]
fn close(c: bool, mut s: String, t: String, u: String) {
    s = if c {
        let b = u;
        t
    } else {
        s
    };
}
