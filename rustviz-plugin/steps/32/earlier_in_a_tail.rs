#![allow(unused)]
fn take(s: String) {}
fn get(s: String) -> Option<String> { Some(s) }

fn close(c: bool, s: String, t: String, u: String) {
    if c {
        let b = u;
        match get(s) {
            None => { let a = t; }
            _ => take(t),
        }
    }
}
