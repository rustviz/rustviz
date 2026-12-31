#![allow(unused)]

fn sixteen(a: i32) {
    a; a; a; a; a; a; a; a; a; a; a; a; a; a; a; a;
}

fn seventeen(a: i32) {
    a; a; a; a; a; a; a; a; a; a; a; a; a; a; a; a; a;
}

fn split(a: i32) {
    a; a; a; a; a; a; a; a; a; a; a; a; a; a; a; a; (
        /* a */ a
    );
}

fn add(a: i32, b: i32) -> i32 { a + b }
fn sum(a:i32,b:i32,c:i32,d:i32)->i32 { add(add(a,b),add(c,d)) }
