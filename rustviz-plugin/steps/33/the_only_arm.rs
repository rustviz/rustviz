#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }
fn take(s: String) {}

fn check(n: u8, s: String, t: String) {
    match n {
        _ => match get(s) {
            None => take(t),
            _ => (),
        },
    }
}
