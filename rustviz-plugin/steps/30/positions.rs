#![allow(unused)]

fn both<'a>(x: &'a i32, y: &'a i32) -> &'a i32 { x }
fn first<'a>(x: &'a i32, y: &i32) -> &'a i32 { x }

fn ties(mut x: i32, mut y: i32) {
    let r = both(&x, &y);
    let q = r;
    y = 1;
    x = 2;
}

fn independent(mut x: i32, mut y: i32) {
    let r = first(&x, &y);
    y = 1;
    let q = r;
    x = 2;
}

fn twice(mut x: i32) {
    let a = first(&x, &x);
    let b = both(&x, &x);
    let p = &x;
    let c = both(p, p);
    let d = both(b, c);
    let last = d;
    x = 2;
}
