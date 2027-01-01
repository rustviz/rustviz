#![allow(unused)]
fn take(s: String) {}
fn get(s: String) -> Option<String> { Some(s) }

fn next(x: String, y: String, z: String) {
    if let None = get(x) {
        take(y);
    } else if let None = get(y) {
        take(z);
    }
}
