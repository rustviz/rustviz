#![allow(unused)]

fn left<'a>(x: &'a mut i32, y: &'a mut i32, z: &'a mut i32) -> &'a mut i32 {
    x
}

fn switch(mut a: i32, mut b: i32, mut c: i32) {
    let p = left(&mut a, &mut b, &mut c);
    let q = p;
    let next = &mut *q;
    *next = 5;
    let r = &*next;
    let copy = *r;
    a = 0;
    b = 0;
}

fn unused(mut a: i32, mut b: i32, mut c: i32) {
    left(&mut a, &mut b, &mut c);
    a = 1;
    c = 2;
}
