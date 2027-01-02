#![allow(unused)]

type Small = u8;

fn wide(n: u64) {}

fn inferred() -> Small {
    let start = 5;
    let target: Small = start;
    wide(5);
    target
}

fn letter(c: char) -> char {
    let byte = b'A';
    let mut mark = 'A';
    mark = c;
    mark
}
