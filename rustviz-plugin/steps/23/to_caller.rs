#![allow(unused)]
fn make() -> String { String::from("another") }

fn last(n: u8, x: String, y: String) -> String {
    match n {
        2 => x,
        1 => make(),
        _ => y,
    }
}

fn explicit(b: bool, x: String, y: String) -> String {
    return if b { x } else { y };
}

fn score(c: char) -> u32 {
    match c {
        'x' => 10,
        'y' => 20,
        _ => 0,
    }
}
