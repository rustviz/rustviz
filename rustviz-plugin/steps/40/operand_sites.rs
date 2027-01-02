#![allow(unused)]

fn pair<'a>(a: &'a u8, b: &'a u8) -> &'a u8 { a }
fn id(x: &str) -> &str { x }

fn same(x: u8) {
    let p = &x;
    let both = pair(p, p);
    pair(&x, p);
    let use_both = both;
}

fn literals() {
    id("x"); id("x");
}
