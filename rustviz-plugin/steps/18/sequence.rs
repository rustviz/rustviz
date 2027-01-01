#![allow(unused)]

fn chain(mut x: i32) {
    let r = &mut x;
    let q = &mut *r;
    *q = 5;
    *r += 1;
    let z = x;
    let w = z;
}

fn both(r: &mut i32) {
    let q = &mut *r;
    *r += *q;
}

fn add(r: &mut i32, n: i32) {
    *r += n;
}

fn last(r: &mut i32) {
    let view = &*r;
    add(r, *view);
}

fn later(r: &mut i32, mut y: i32) {
    let q = &*r;
    y = *q;
    *r = y;
}

fn renew(mut s: String) {
    let mut old = &s;
    s.push('!');
    let now = &s;
}
