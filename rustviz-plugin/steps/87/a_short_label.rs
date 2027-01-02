#![allow(unused)]

fn label(s: &str, n: i32) -> &str {
    match n {
        0 => (
            "none"
        ),
        _ => s.trim(),
    }
}

fn explicit(s: &str, n: i32) -> &str {
    return match n {
        0 => s,
        _ => s.trim(),
    };
}
