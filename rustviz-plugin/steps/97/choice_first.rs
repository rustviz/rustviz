#![allow(unused)]

fn two(left: &String, right: &String) {}

fn first(c: bool, a: String, b: String) {
    two(if c { &a } else { &b }, &a);
}
