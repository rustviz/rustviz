#![allow(unused)]

fn pick<'a>(a: &'a i32, b: &'a i32) -> &'a i32 {
    if *a > *b { a } else { b }
}

fn second(c: bool, mut a: i32, mut b: i32) {
    let r = pick(&a, &b);
    if c {
        let left = &mut a;
    }
    let right = &mut b;
}
