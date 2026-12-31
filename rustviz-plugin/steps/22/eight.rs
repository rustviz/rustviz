#![allow(unused)]
fn take(s: String) {}

fn eight(n: u8, s: String) {
    match n {
        0 => take(s),
        1 => (),
        2 => take(s),
        3 => (),
        4 => take(s),
        5 => (),
        6 => take(s),
        _ => (),
    }
    ()
}
