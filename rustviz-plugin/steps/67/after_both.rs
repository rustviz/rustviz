#![allow(unused)]
fn same(c: bool, mut a: i32, mut b: i32) {
    let r = if c { &b } else { &a };
    let x = &mut a;
    let y = &mut b;
}

fn different(c: bool, mut a: i32, mut b: i32) {
    let r = if c { &mut a } else { &mut b };
    a += 1;
    let old = b;
}

fn three(k: u8, mut a: i32, mut b: i32, mut c: i32) {
    let r = match k {
        1 => &mut c,
        2 => &mut b,
        _ => &mut a,
    };
    let x = a;
    let y = b;
    let z = c;
}
