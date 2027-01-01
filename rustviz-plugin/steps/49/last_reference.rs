#![allow(unused)]

fn text(s: &str) -> &str {
    return
        s
}

fn written(s: &str) -> &str {
    return s;
}

fn tail(s: &str) -> &str {
    s
}

fn read(mut s: String) {
    let r = text(&s);
    let copy = r;
    s = String::new();
}
