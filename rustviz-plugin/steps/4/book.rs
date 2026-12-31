#![allow(unused)]

fn take(text: String) {}
fn keep(text: String) -> String { text }

fn book() {
    let s1 = String::from("hello");
    let s2 = s1;
    take(s2);
    let mut x = keep(String::from(
        "long",
    ));
    x = keep(x);
    x = String::from("new");
    x;
}

fn onward(s: String) {
    take(keep(s));
}
