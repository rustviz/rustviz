#![allow(unused)]
fn both(c: bool, mut a: i32, mut b: i32) {
    let q;
    {
        let p = if c { &mut a } else { &mut b };
        q = &mut *p;
    }
    *q = 3;
}

fn some(c: bool, d: bool, mut a: i32, mut b: i32, mut t: i32) {
    let q;
    {
        let p = if c { &mut a } else { &mut b };
        if d {
            q = &mut *p;
        } else {
            q = &mut t;
        }
    }
    *q = 7;
}

fn two_lengths(c: bool, mut a: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        if c {
            x = &*p;
            y = x;
        } else {
            x = &*p;
            y = &*p;
        }
    }
    let sum = *x + *y;
}
