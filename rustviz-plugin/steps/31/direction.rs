#![allow(unused)]

fn shorter<'a: 'b, 'b>(x: &'a i32, y: &'b i32) -> &'b i32 { x }
fn longer<'a: 'b, 'b>(x: &'a i32, y: &'b i32) -> &'a i32 { x }

fn change(mut x: i32, mut y: i32) {
    let p = shorter(&x, &y);
    let copy = p;
    y = 1;

    let q = longer(&x, &y);
    y = 2;
    let other = q;
    x = 3;
}
