#![allow(unused)]
fn take(s: String) {}

fn empty(p: Option<String>, s: String) {
    if let None = p {
        take(s);
    }
    let after = p;
}

fn fallback(p: Option<String>, q: Option<String>) -> Option<String> {
    if let None = p {
        q
    } else {
        p
    }
}
