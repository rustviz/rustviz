#![allow(unused)]

fn larger<'a>(a: &'a i32, b: &'a i32) -> &'a i32 {
    if *a > *b { a } else { b }
}

fn main() {
    let x = 3;
    let y = 5;
    let m = larger(&x, &y);
    println!("the larger one is {m}");
}

fn flag<'a>(first: &bool, a: &'a i32, b: &'a i32) -> &'a i32 {
    if *first { a } else { b }
}

fn number<'a>(n: &i32, a: &'a i32, b: &'a i32) -> &'a i32 {
    match *n {
        0 => a,
        _ => b,
    }
}
