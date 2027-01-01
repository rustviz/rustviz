#![allow(unused)]

fn change(p: &mut i32) {
    *p += 1;
}

fn outside(c: bool, mut n: i32) {
    let q: &mut i32;
    {
        let p = &mut n;
        q = &mut *p;
    }
    if c {
        *q = 1;
    }
    n = 0;
}

fn inside(c: bool, mut n: i32) {
    let p = &mut n;
    let q = &mut *p;
    if c {
        let k = *q;
    } else {
        change(p);
    }
    n = 0;
}

fn point(c: bool, mut n: i32) {
    let p = &mut n;
    let q = &mut *p;
    if c {
        change(&mut *q);
    }
    *p = 2;
}

fn pair(c: bool, mut n: i32) {
    let a: &i32;
    let b: &i32;
    {
        let p = &mut n;
        a = &*p;
        b = &*p;
    }
    if c {
        let one = *a;
    } else {
        let two = *b;
    }
    n = 3;
}
