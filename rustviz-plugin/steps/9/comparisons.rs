#![allow(unused)]

fn compare(a: char, b: char, n: u16, done: bool) -> bool {
    let same = a == b;
    let changed = same != done;
    let before = n < 5;
    let after = n >= 3;
    let first = a > b;
    changed <= after
}

fn observe(x: f32, y: f32) -> bool {
    x + x !=
        -y
}

fn guarded(a: bool, b: bool) -> bool { a && b }
fn inverted(a: bool) -> bool { !a }
fn text(a: String, b: String) -> bool { a == b }
fn bits(x: u32) -> u32 { x << 1 }
fn converted(x: u32) -> i64 { x as i64 }
