#![allow(unused)]

fn saved<'a>(first: bool, a: &'a str, b: &'a str) -> &'a str {
    let title = if first { a } else { b };
    title
}

fn by_number<'a, 'b: 'a>(long: &'b str, short: &'a str, n: i32) -> &'a str {
    match n {
        0 => long,
        1 => short,
        2 => long,
        _ => short,
    }
}

// Here the titles are ASCII, so byte 3 is a character boundary.
fn preview(s: &str) -> &str {
    if s.len() > 3 {
        &s[..3]
    } else {
        s
    }
}

fn label(s: &str, n: i32) -> &str {
    match n {
        0 => s,
        1 => s,
        _ => "big",
    }
}
