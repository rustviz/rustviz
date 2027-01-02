#![allow(unused)]

fn append(c: bool, mut s: String) {
    s.push_str(if c { "yes" } else { "no" });
}
