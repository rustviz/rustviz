#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }

fn named(s: String) {
    let p = get(s);
    if let None = p {
    }
    let q = p;
}

fn temporary(s: String) {
    if let None = get(s) {
    }
}
