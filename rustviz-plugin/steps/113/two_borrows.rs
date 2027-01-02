#![allow(unused)]

fn larger<'a>(x: &'a i32, y: &'a i32) -> &'a i32 {
    if *x > *y { x } else { y }
}

fn add(mut c: Vec<i32>) {
    let p = larger(&c[0], &c[1]);
    c.push(*p);
}
