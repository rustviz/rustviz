#![allow(unused)]

fn loops(mut x: String) { x = x; x = x; }

fn exchanges(mut a: i32, mut b: i32, mut c: i32) {
    a=b; b=c; c=a; a=b; b=c; c=a; a=b; b=c; c=a;
}

fn left(a: i32) -> i32 { a } fn right(b: i32) -> i32 { b }

fn together(a: i32, b: i32) -> i32 { a }
fn sum(a:i32,b:i32,c:i32,d:i32)->i32 {
    together(together(a,b),together(c,d))
}
