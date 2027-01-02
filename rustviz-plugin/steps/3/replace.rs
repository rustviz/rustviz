#![allow(unused)]

fn take(s: String) {}

fn fresh(mut x: String) {
    let y: String;
    x = x;
    y = x;
    x = String::from("first");
    x = String::from("second");
    take(x);
    String::from("forgotten");
}
