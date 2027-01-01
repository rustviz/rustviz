#![allow(unused, unreachable_patterns)]
fn take(s: String) {}

fn first(n: u8, s: String) {
    match n { 1 => take(s), _ => () }
}

fn mention(s: String) {
    let n: u8;
    match n { _ => take(s) }
}

fn shadow(n: u8, s: String) {
    match n {
        0 => (),
        0 => take(s),
        _ => (),
    }
}

fn guard(n: u8, c: bool, s: String) {
    match n {
        0 if c => take(s),
        _ => (),
    }
}

fn last(b: bool, s: String) {
    match b { false => take(s), _ => () }
}
