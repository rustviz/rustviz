#![allow(unused)]

fn short(s: &String, empty: bool) -> bool {
    if empty {}
    s.len() < 8
}

fn take(n: usize) {}

fn argument(s: &String, more: bool) {
    take(if more { s.len() + 1 } else { 0 });
}

fn saved(s: &String, more: bool) {
    let n;
    n = if more { s.len() + 1 } else { 0 };
    let j = if more { s.len() + 2 } else { n };
}
