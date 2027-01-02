#![allow(unused, overlapping_range_endpoints, overflowing_literals, unreachable_patterns, irrefutable_let_patterns)]
const START: u8 = 3;
const STOP: u8 = 7;
fn count(x: i32) {}
fn send(s: String) {}
fn see(n: &i32) {}
fn echo(n: i32) -> i32 { n }
fn finish(a: &i32, b: i32) {}

fn predicate(mut n: i32) {
    if let a @ 1..=10 = &mut n {
        *a = 3;
    }
    count(n);
}

fn copy_name(mut n: i32) {
    if let &k @ -10..0 = &n {
        count(k);
    }
    n = 3;
}

fn obtained(n:i32) -> i32 {
    if let a @ 1..=5 = echo(n) {
        a
    } else {
        n
    }
}

fn prepared(mut n: i32, mut x: i32) {
    let r = &n;
    finish(&x, match *r {
        -1..4 => 1,
        3..10 => *r,
        _ => 10,
    });
    n = 3;
    x = 4;
}

fn hold(mut a: i32, mut b: i32, mut k: i32, c: bool) {
    let p = &a;
    let q = &b;
    let r = &k;
    if c {
        a = 1;
        k = 2;
    } else {
        match *r {
            1..=5 => see(p),
            6 => k = 3,
            7..10 => see(q),
            _ => b = 8,
        }
    }
}

fn delayed(mut n:i32, c:bool) {
    let p=&n;
    if c {
        n = 3;
    } else {
        match *p {
            0..=9 => n=4,
            _ => n=0,
        }
    }
}

fn forked(mut a:i32, mut b:i32, c:bool) {
    let p=if c { &mut a } else { &mut b };
    match *p {
        0..2 => *p = 0,
        -1 => count(*p),
        _ => a = 3,
    }
    b = 4;
}

fn resets(mut n:i32, mut m:i32) {
    let mut p=&mut n;
    match *p {
        ..=0 => count(*p),
        1..9 => p=&mut m,
        _ => (),
    }
    *p=7;
}

fn repeat(mut n: i32) {
    let p=&mut n;
    let q=&*p;
    match *q {
        0..4 => *p=0,
        5..=10 => see(q),
        _ => n=7,
    }
    n=6;
}

fn active(mut n:i32, s:String) {
    let p=&n;
    match *p {
        2..=5 => n=8,
        _ => if n < 20 { send(s) },
    }
}

fn simple(x:i32)->bool {
    match x {
        1 => true,
        _ => if x < 5 { true } else { false },
    }
}

fn simple_again(x:i32)->bool {
    match x {
        1 => true,
        _ => x < 5,
    }
}

fn meet(n:u8,s:String) {
    match n {
        b'a'..=b'z' => send(s),
        97 => (),
        _ => (),
    }
}

fn gap(n:i8) {
    match n {
        -128..=-1 => (),
        0..=127 => (),
        _ => (),
    }
}

fn first(x:u8) {
    match x {
        START..=STOP => (),
        _ => (),
    }
}

fn last(x:u8) {
    if let ..STOP = x {}
}

fn closed(x:u8) {
    if let 0..=255 = x {
        count(0);
    }
}

fn under(x:u8) {
    match x {
        257..=258 => count(0),
        _ => (),
    }
}

fn repeated_bits(x:u8) {
    match x {
        257 => count(0),
        1 => count(1),
        _ => count(2),
    }
}

fn lone_key(n:i32)->i32 {
    match n {
        0..=0 => 0,
        _ => 1,
    }
}

fn masked(c:char)->i32 {
    match c {
        '\0'..='\u{d7fe}' => 1,
        '\u{d7ff}'..'\u{e000}' => 2,
        '\u{e000}' => 3,
        _ => 4,
    }
}

fn narrowed(x:i32) {
    match x {
        -1..1 => count(0),
        1..3 => count(1),
        2..5 => count(2),
        n @ 5..10 => count(n),
        10..12 => (),
        12..14 => (),
        14..16 => (),
        _ => (),
    }
}

fn six(x:i32,c:bool) {
    match x {
        1..2=>(),
        _=>(),
    }
    match x {
        1..2=>(),
        _=>(),
    }
    match x {
        1..2=>(),
        _=>(),
    }
    match x {
        1..2=>(),
        _=>(),
    }
}

fn width(x:usize) {
    (match x {
        0..=3=>(),
        4=>(),
        5=>(),
        6=>(),
        7=>(),
        8=>(),
        9=>(),
        10=>(),
        _=>(),
    });
}

fn after() {
    let s = String::new();
    send(s);
}
