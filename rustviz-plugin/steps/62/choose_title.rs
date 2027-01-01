#![allow(unused)]

fn title<'a, 'b: 'a>(full: &'b str, short: &'a str, width: i32) -> &'a str {
    match width {
        0 => full,
        1 => full,
        _ => short,
    }
}
