#![allow(unused)]

fn greater<'a>(left: &'a i32, right: &'a i32) -> &'a i32 {
    if *left > *right { left } else { right }
}

fn scores(a: i32, b: i32, c: i32) {
    let mut best = greater(&a, &b);
    let first = best;
    best = greater(best, &c);
    let old = *first;
    let new = *best;
    println!("{old} then {new}");
}
