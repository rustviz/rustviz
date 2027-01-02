#![allow(unused)]

// The byte positions are valid character boundaries.
fn first(line: &str, end: usize) -> &str {
    line[..end].trim()
}

fn middle(line: &str, start: usize, end: usize) -> usize {
    line[start..end].len()
}

fn count(text: &String) {
    let n = text[..].trim().len();
    println!("{n}");
}
