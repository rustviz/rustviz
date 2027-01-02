#![allow(unused)]

fn id(p: &u8) -> &u8 { p }

fn copies(mut x: u8) {
    id(&x);
    let p = &x;
    id(p);
    let q = id(p);
    id(q);
    x = 1;
}

fn parameter(p: &u8) {
    id(p); id(p);
}
