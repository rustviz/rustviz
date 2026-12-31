#![allow(unused)]

fn update(mut x: i32) -> i32 {
    let r = &mut x;
    let n = *r;
    *r = 8;
    *r += n;
    x
}

fn back(mut x: i32) {
    let r = &x;
    x = *r;
}

fn child(r: &mut i32) {
    let q = &*r;
    *r = *q;
}

fn pick(r: &mut i32) -> i32 {
    *r = 4;
    1
}

fn after(r: &mut i32) {
    *r += pick(r);
}

fn before(r: &mut i32) {
    *r = *r + pick(r);
}
