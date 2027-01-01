#![allow(unused)]

fn now(mut s: String) {
    let old = &s;
    s.push_str("!");
}

fn next(mut s: String) {
    let mut view = s.as_str();
    s
        .push_str("?");
}
