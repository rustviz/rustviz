#![allow(unused)]

fn both<'a>(a: &'a String, b: &'a String) -> &'a String { a }

fn first(mut x: String, mut y: String) {
    let r = both(&x, &y);
    let copy = r;
    y.push_str("?"); x.push_str("!");
    let after = y;
}
