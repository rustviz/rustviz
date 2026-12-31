#![allow(unused)]

fn share(mut s: String) {
    let r = s.as_str();
    let q = r;
    s = String::from("new");
}

fn last(mut s: String) {
    s.as_str();
    let q;
    q = s.as_str();
    let z: &str = s.as_str();
    let moved = s;
}
