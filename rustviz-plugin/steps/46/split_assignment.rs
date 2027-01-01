#![allow(unused)]

fn change(mut s: String) {
    let mut r = s.as_str();
    s =
        String::new();
}

fn value(mut n: u8) {
    let r = &n;
    n =
        n + 1;
}
