#![allow(unused)]

fn pick(s: &str, n: i32) -> &str {
    match n {
        0 => s,
        _ => s.trim(),
    }
}

fn reversed(s: &str, n: i32) -> &str {
    match n {
        0 => s.trim(),
        _ => s,
    }
}

fn braced(s: &str, n: i32) -> &str {
    match n {
        0 => { s }
        _ => { s.trim() }
    }
}
