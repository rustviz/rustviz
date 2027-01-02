#![allow(unused)]
fn token(n: u8) {}
fn value(n: i32) {}
fn send(s: String) {}

fn boundary(x: i16) -> i16 {
    match x {
        0..=10 => 1,
        -1 => 2,
        8..12 => 3,
        13 => 4,
        14 => 5,
        _ => 6,
    }
}

fn on_a_rail(x: u8) -> i32 {
    match x {
        1 => 1,
        3..9 => 2,
        12 => 3,
        18..=22 => 4,
        13 => 5,
        _ => 6,
    }
}

fn inside(x: u8) -> i32 {
    match x {
        ..=8 => 1,
        4..10 => 2,
        10..=20 => 3,
        11..21 => 4,
        _ => 5,
    }
}

fn closed(x: char) -> i32 {
    match x {
        '\0'..='\u{D7FF}' => 1,
        '\u{E000}'..='\u{10FFFF}' => 2,
    }
}

fn single(x: i32) -> bool {
    if let a @ -1..=-1 = x { true } else { false }
}

fn open_top(x: i8) {
    if let 127.. = x { value(1) }
}

fn open_end(x: u8) {
    if let ..=0 = x { value(1) }
}

fn byte(x: u8) -> u8 {
    match x {
        b'0'..=b'9' => 0,
        k @ b'a' ..= b'z' => k,
        _ => 99,
    }
}

fn at(x: &i16) {
    if let &k @ -3..=1 = x {
        value(1);
    }
}

fn triple(x: usize) -> i32 {
    match x {
        0usize => 3,
        1..5 => 2,
        44 => 6,
        5..19 => 7,
        ..99 => 9,
        _ => 1,
    }
}

fn end_test(x: i32, a:String) {
    match x {
        ..0 => (),
        1..=5 => send(a),
        _ => if x < 14 { value(x) },
    }
}

fn direct(x:i32) -> i32 {
    match x {
        1..4 => match x {
            1 => 3,
            2..=5 => 9,
            _ => 7,
        },
        _ => match x {
            1..4 => 7,
            _ => 1,
        },
    }
}

fn no_more(x:i32) {
    if let -2147483648..=2147483647 = x { token(3); }
}

fn chain(x:u8)->u8 {
    match x {
        0..=1 => 0,
        2..=3 => 1,
        4..=5 => 2,
        6..=7 => 3,
        8..=9 => 4,
        10..=11 => 5,
        _ => 6,
    }
}

fn grouped(x:u8) -> u8 {
    match x {
        (1 .. 6) => 0,
        n @ (6 ..= 8) => n,
        _ => 1,
    }
}

fn bang(x: i32) -> i32 {
    match -x {
        -10..=4 => x,
        _ => 8,
    }
}

fn constructor(s: String) {
    match 2 {
        1..=5 => send(s),
        _ => (),
    }
}

fn scanner(mut n:i32) {
    let r = &n;
    match *r {
        0..1 => (),
        1..=10 => n = -1,
        _ => n = -2,
    }
}

fn store(mut p: i32, s:String) {
    let r = &p;
    let other=match *r {
        0..2 => 0,
        n @ 2..=5 => n,
        _ => -1,
    };
    p = other;
    send(s);
}

fn wildcard(n:i32) -> i32 {
    match n {
        1..=10 => 1,
        _ => if n < 80 { 2 } else { 3 },
    }
}
