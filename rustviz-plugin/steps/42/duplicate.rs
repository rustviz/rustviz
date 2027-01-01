#![allow(unused)]

fn duplicate(mut s: String) {
    s.push_str(&s.clone());
    let after = s;
}
