#![allow(unused)]

fn say(t: &str) {}

fn x(c: bool, a: &String) {
    say(if c { a } else { "none" });
}

fn append(c: bool, a: &String, mut s: String) {
    s.push_str(if c { a } else { "none" });
}
