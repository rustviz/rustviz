#![allow(unused)]

fn fresh(s: String) {
    let as_str = s.as_str();
    let copy = as_str;
    let next = s;
}

fn saved(s: &String) {
    let as_str = s.as_str();
    let copy = as_str;
}

fn as_str(s: &String) -> &str { "" }

fn own(s: &String) {
    let as_str = as_str(s);
    let copy = as_str;
}
