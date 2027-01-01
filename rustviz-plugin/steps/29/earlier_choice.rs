#![allow(unused)]
fn change(c: bool, d: bool, mut s: String, t: String, u: String) {
    s = if c { s } else { t };
    s = if d { u } else { s };
}
