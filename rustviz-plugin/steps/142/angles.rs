#![allow(unused)]
#[repr(i8)]
enum S { North = -5, South = 16, West = -8, East }
fn accept(x:i32) {}
fn send(s:String) {}
fn see(t: &i32) {}
fn call(t: &i32) -> i32 { *t }

fn extremes(n:i128) {
    match n {
        170141183460469231731687303715884105727 | -170141183460469231731687303715884105728 => (),
        _ => (),
    }
}

fn top(n:u128) {
    match n {
        340282366920938463463374607431768211455 | 1..=340282366920938463463374607431768211454 => (),
        _ => (),
    }
}

fn tags(c:S) {
    match c {
        S::East | S::South => (),
        S::West | S::North => (),
    }
}

fn just_enough(n:u8) {
    match n {
        ..=35 | 36 => (),
        37.. | 25..=39 => (),
    }
}

fn full(n:u8) {
    match n {
        0 | 255 => (),
        1..=254 => (),
    }
}

fn rest(n:i32) {
    match n {
        0 => (),
        v @ (1 | _) => accept(v),
    }
}

fn skip(n: i32) {
    match n {
        0..=4 => (),
        v @ (5 | _) => accept(v),
    }
}

fn fill(n: i32) {
    match n {
        1 => (),
        v @ (8..10 | _) => accept(v),
    }
}

fn paren(n: i32) {
    match n {
        x @ ((8 | 6) | (1..=4 | 5)) => accept(x),
        _ => (),
    }
}

fn repeating(mut i:i32, b:bool) {
    let p=&i;
    if b {
        match *p {
            1 | 5 => i=3,
            9 | 11 => see(p),
            _ => i=0,
        }
    } else {
        i=1;
    }
}

fn stack(mut i:i32, b:bool, s:String) {
    let p=&i;
    if let 2 | 3 = *p {
        if b { send(s); }
    }
    match *p {
        6..8 | 12 => i=3,
        21 | 3 => see(p),
        _ => (),
    }
}

fn lend(s:String, a: i32, b:i32) {
    let p=&a;
    let q=&b;
    match call(p) {
        2..6 | 8 => send(s),
        7 | 11 => see(q),
        _=>see(p),
    }
}
