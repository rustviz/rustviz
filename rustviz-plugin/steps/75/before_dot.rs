#![allow(unused)]

fn separate<'a>(c: bool, a: &'a str, b: &'a str) -> &'a str {
    let word = if c { a } else { b };
    word.trim()
}

fn either<'a>(c: bool, a: &'a str, b: &'a str) -> &'a str {
    (if c { a } else { b }).trim()
}

fn count(c: bool, a: &str, b: &str) -> usize {
    (match c {
        true => a,
        false => b,
    }).len()
}

fn part(c: bool, a: &str, b: &str) -> usize {
    ({ if c { a } else { b } }).len()
}
