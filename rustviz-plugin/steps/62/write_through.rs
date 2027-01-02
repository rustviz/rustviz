#![allow(unused)]

fn digit(x: &mut i32) -> &mut i32 {
    x
}

fn main() {
    let mut a = 4;
    let c = digit(&mut a);
    *c = 9;
    println!("{a}");
}
