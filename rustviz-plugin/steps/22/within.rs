#![allow(unused)]
fn take(s: String) {}
fn pause() {}

fn within(n: u8, c: bool, x: String) {
    match n {
        1 => if c { take(x) },
        0 => match c {
            false => take(x),
            true => pause(),
        },
        _ => (),
    }
    ()
}

fn constant(x: String) {
    match false {
        true => take(x),
        _ => (),
    }
    ()
}
