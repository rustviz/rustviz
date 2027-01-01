#![allow(unused)]
fn take(i: i32) {}
fn zero() -> i32 { 0 }

fn numbers(n: i32) {
    let x = match n {
        0 => -1,
        1 => n + 1,
        _ => zero(),
    };
    take(x);
}

fn constant(b: bool) -> i32 {
    let k = if b { 4 } else { 5 };
    k
}

fn calculated(b: bool, n: i32) -> i32 {
    if b { n + 3 } else { n - 3 }
}
