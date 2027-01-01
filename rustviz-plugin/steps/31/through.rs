#![allow(unused)]

fn through<'a, 'b, 'c>(x: &'a i32, y: &'c i32) -> &'c i32
where
    'a: 'b,
    'b: 'c,
{
    x
}

fn join<'x: 'z, 'y: 'z, 'z>(x: &'x i32, y: &'y i32) -> &'z i32 { y }

fn again(mut x: i32, mut y: i32, mut z: i32) {
    let a = through(&x, &y);
    let b = through(&y, &z);
    let q = join(a, b);
    let copy = q;
    x = 1;
}
