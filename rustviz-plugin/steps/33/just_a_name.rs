#![allow(unused)]
fn take(s: String) {}

fn before(s: String) {
    let n: u8;
    match n {
        _ => take(s),
    }
}

fn compare(n: u8, s: String) {
    match n {
        0 => take(s),
        _ => (),
    }
}
