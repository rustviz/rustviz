#![allow(unused)]
fn take(s: String) {}

fn again(c: bool, mut s: String, t: String, u: String) {
    if c { take(s); }
    if c { s = t; }
    if c { s = u; }
    ()
}
