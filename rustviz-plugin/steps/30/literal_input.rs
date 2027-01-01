#![allow(unused)]
fn number(n: i32) {}
fn count(n: i32) -> i32 { n }

fn select(n: u8, x: i32, y: i32) {
    number(match n {
        0 => x,
        1 => x + y,
        2 => count(y),
        _ => 42,
    });
}
