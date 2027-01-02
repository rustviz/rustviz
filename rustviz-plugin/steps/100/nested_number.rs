#![allow(unused)]

fn number(n: i32) {}

fn choose(n: u8, c: bool) {
    number(match n {
        0 => if c { 1 } else { 2 },
        _ => 3,
    });
}
