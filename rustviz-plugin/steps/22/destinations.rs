#![allow(unused)]
fn take(s: String) {}
fn fresh() -> String { String::from("fresh") }

fn fill(n: u8, x: String, y: String) {
    let s: String;
    match n {
        1 => s = x,
        0 => s = y,
        _ => s = fresh(),
    }
    take(s);
}

fn maybe(n: u8, mut x: String, y: String) {
    match n {
        1 => { take(x); }
        0 => { take(y); }
        _ => {}
    }
    x = fresh();
    take(x);
}
