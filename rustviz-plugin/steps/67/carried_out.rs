#![allow(unused)]
fn from_block(c: bool, mut a: i32, mut b: i32) {
    let q: &mut i32;
    q = if c {
        let p = &mut a;
        &mut *p
    } else {
        let r = &mut b;
        &mut *r
    };
    *q = 18;
}

fn nested(c: bool, k: u8, mut a: i32, mut b: i32, mut t: i32) {
    let q: &mut i32 = if c {
        match k {
            1 => &mut a,
            2 => &mut b,
            _ => &mut t,
        }
    } else {
        &mut b
    };
    *q = 9;
}

fn only_a_mention(c: bool, mut a: i32) {
    let p = &mut a;
    let q;
    if c {
        q = &*p;
    } else {
        *p = 4;
    }
    match q { _ => () }
}
