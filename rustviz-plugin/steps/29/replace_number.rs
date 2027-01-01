#![allow(unused)]
fn add(c: bool, mut i: i32, j: i32) -> i32 {
    i = if c {
        i + 1
    } else {
        j
    };
    i
}

fn sign(n: i8) -> i8 {
    let x;
    x = match n { -1 => 1, 0 => 0, _ => n };
    x
}
