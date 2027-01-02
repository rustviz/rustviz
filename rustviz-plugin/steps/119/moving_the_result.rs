#![allow(unused)]

fn bigger<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a > *b { a } else { b }
}

fn update(mut left: i32, mut right: i32, mut other: i32, c: bool) {
    let top = bigger(&mut left, &mut right);
    let best = if c { &mut other } else { top };
    *best += 1;
    println!("{left} {right} {other}");
}

fn pass(x: &mut String) -> &mut String {
    x
}

fn both(mut a: String, mut b: String, c: bool) {
    let m = pass(&mut a);
    let n = pass(&mut b);
    let j = if c { n } else { m };
    j.push('x');
    println!("{a} {b}");
}

fn twice(mut a: i32, mut b: i32, mut u: i32, mut v: i32, c: bool, d: bool) {
    let top = bigger(&mut a, &mut b);
    let r = if c { &mut u } else { top };
    let j = if d { &mut v } else { r };
    *j += 1;
    println!("{a} {b} {u} {v}");
}
