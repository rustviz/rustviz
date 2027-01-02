#![allow(unused)]

fn append(n: i32, a: String, mut s: String) {
    s.push_str(match n {
        0 => "none",
        _ => a.trim(),
    });
}
