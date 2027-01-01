#![allow(unused, irrefutable_let_patterns)]
fn take(s: String) {}

fn before(s: String) {
    match { s } { _ => () }
}

fn condition(n: u8) {
    if let _ = n {}
}

fn value(s: String) -> String {
    match s { _ => s }
}

fn inside(c: bool, s: String) {
    match s {
        _ => if c { take(s); }
    }
}
