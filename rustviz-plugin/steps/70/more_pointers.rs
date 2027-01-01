#![allow(unused)]

fn copy(c: bool, mut a: i32, mut b: i32) {
    let p = &mut a;
    let q = &mut b;
    if c {
        *p = *q;
    } else {
        *q -= *p;
    }
    let total = a + b;
}

fn advance(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        *p += *p;
    }
    *p = 1;
}

fn size(k: u8, mut v: Vec<usize>) {
    let p = &mut v;
    let first = &*p;
    let other = first;
    match k {
        0 => p.push(first.len() + other.len()),
        1 => {
            let n = other.len();
        }
        _ => (),
    }
    let current = v.len();
}

fn use_both(p: &mut i32, q: &mut i32) {
    *p = *q;
}

fn together(first: bool, mut x: i32, mut y: i32) {
    let p = &mut x;
    let q = &mut y;
    if first {
        use_both(p, q);
    } else {
        use_both(q, p);
    }
    let sum = x + y;
}

fn erase(c: bool, mut msg: String) {
    let mut q = &mut msg;
    if c {
        *q = q.clone();
    }
    let text = msg;
}
