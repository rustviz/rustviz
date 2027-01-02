#![allow(unused)]

fn two(left: &String, right: &String) {}

fn last(c: bool, a: String, b: String) {
    two(&a, if c { &a } else { &b });
}
