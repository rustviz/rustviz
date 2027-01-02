#![allow(unused)]

// Both functions take a nonempty ASCII string.
fn ending(s: &str, n: i32) -> &str {
    match n {
        0 => s,
        1 => &s[1..],
        _ => s.trim(),
    }
}

fn local(s: &str, n: i32) -> &str {
    let part = match n {
        0 => s,
        1 => &s[1..],
        _ => s.trim(),
    };
    part
}
