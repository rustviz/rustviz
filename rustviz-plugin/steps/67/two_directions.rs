#![allow(unused)]
fn opposite(c: bool, mut a: i32, mut b: i32) {
    let mut p: &mut i32;
    let q: &mut i32;
    if c {
        p = &mut a;
        q = &mut *p;
        // Try reading p here.
    } else {
        q = &mut b;
        p = &mut *q;
        // And here.
    }
    // And after the join.
}

fn still_fresh(c: bool, mut a: i32, mut b: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = p;
    } else {
        q = &b;
        p = q;
    }
    let sum = *p + *q;
    a = 3;
}
