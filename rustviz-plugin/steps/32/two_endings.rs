#![allow(unused)]
fn take(s: String) {}
fn get(s: String) -> Option<String> { Some(s) }

fn first(s: String, t: String) {
    if let None = get(s) {
        let b = t;
    } else {
        take(t);
    }
}
