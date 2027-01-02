#![allow(unused)]

fn replace(c: bool, n: usize) {
    let r = &n;
    let mut k = 1;
    k = if c { *r } else { 0 };
    println!("{k}");
}

fn either(c: bool, a: i32, b: i32) {
    let p = &a;
    let q = &b;
    let mut k = 1;
    println!("{k}");
    k = if c {
        *p
    } else {
        *q
    };
    println!("{k}");
}
