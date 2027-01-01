#![allow(unused)]

fn before(mut s: String) {
    let mut view = &s;
    let t = s;
}

fn after(mut s: String) {
    let mut view: &str = &s;
    s.push_str("!");
}
