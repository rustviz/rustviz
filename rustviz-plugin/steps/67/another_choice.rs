#![allow(unused)]
fn add(x: &mut i32) {}

fn reborrow(c: bool, d: bool, mut a: i32, mut b: i32, mut t: i32) {
    let p = if c { &mut a } else { &mut b };
    let q;
    if d {
        q = &mut *p;
    } else {
        q = &mut t;
        *p = 4;
    }
    *q = 9;
    a = 8;
}

fn chosen(c: bool, d: bool, mut a: i32, mut b: i32) {
    let p = &mut a;
    let q;
    if c {
        q = &mut *p;
    } else {
        q = &mut b;
    }
    if d {
        add(q);
    }
    add(p);
}
