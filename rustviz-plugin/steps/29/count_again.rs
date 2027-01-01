#![allow(unused)]
fn count(c: bool, mut n: i32) {
    let r = &n;
    n = if c { n } else { 0 };
}

fn also(mut s: u8) {
    let r = &s;
    s = if true { s } else { 0 };
}
