#![allow(unused)]

fn signed(a: i8, b: i16, c: i32, d: i64, e: i128, f: isize) -> i8 {
    let saved = e;
    -128
}

fn unsigned(g: u8, h: u16, i: u32, j: u64, k: u128, l: usize) -> usize {
    let saved = j;
    l
}

fn fraction(x: f32) -> f64 {
    let y = x;
    -0.25
}
