#![allow(unused)]
fn take(s:String) {}
fn show(n:i32) {}
fn n() -> i32 { 2 }
fn one(p:i32) -> i32 {
    match p {
        1..=5 => 1,
        _ => 0,
    }
}
fn main() {
    let n = 4;
    match n {
        1..=5 => println!("small"),
        _ => println!("big"),
    }
}
fn pair(c:char, s:String) {
    match c {
        'a'..='z' => take(s),
        'A'..='Z' => show(2),
        _ => (),
    }
}
fn let_range(c:char, s:String) {
    if let 'a'..='z' = c {
        take(s);
    }
}
fn lone(x:i32) {
    if let -1..1 = x { show(x); } else { show(1); }
}
fn starts(n:i8) {
    match n {
        ..0 => (),
        0 => (),
        1.. => (),
    }
}
fn signed(n:i32,s:String) {
    match n {
        ..=-4 => show(1),
        -3..0 => take(s),
        0 => (),
        k => show(k),
    }
}
fn select(x:u8) -> u8 {
    match x {
        0..=10 => 1,
        11..=255 => 2,
    }
}
fn last(x:u8) -> u8 {
    match x {
        0 => 1,
        1.. => 2,
    }
}
fn not_zero(x:i8) -> bool {
    match x {
        -128..=-1 => true,
        0 => false,
        1..=127 => true,
    }
}
fn split(x:i32) -> i32 {
    match x {
        1..=8 => x,
        6..99 => x,
        5 => x,
        _ => 0,
    }
}
fn handled(x:i32, s:String) {
    match x {
        -100..0 => take(s),
        -35..100 => show(x),
        _ => (),
    }
}
fn earlier(x:i32) -> i32 {
    match x {
        -1 => 1,
        1..=5 => 2,
        6 => 3,
        7.. => 4,
        k => k,
    }
}
fn point(x:i16) -> i32 {
    match x {
        3..=3 => 1,
        4..5 => 2,
        n => 0,
    }
}
fn fitted(t:u8) -> i32 {
    match t {
        250.. => 1,
        1..=3 => 2,
        0 => 3,
        ..=6 => 4,
        _ => 5,
    }
}
fn answer(key:i32) -> i32 {
    match key {
        n @ 0..10 => n,
        v @ ..=100 => v,
        _ => 0,
    }
}
fn by_ref(x:&i32) {
    match x {
        q @ 1..=6 => show(*q),
        n => show(*n),
    }
}
fn through(x:&mut i32) {
    match *x {
        ref mut a @ 0..=4 => *a = 2,
        _ => *x = 3,
    }
}
fn borrow(mut x:i32) {
    if let ref mut y @ -1..42 = x {
        *y = 0;
    }
    show(x);
}
fn raw() -> i32 {
    match n() {
        ..0 => 1,
        0..=50 => 2,
        v => v,
    }
}
fn no_name() -> bool {
    if let 4..=7 = n() { true } else { false }
}
fn borrowed() -> i32 {
    match &n() {
        0..=4 => 1,
        &v => v,
    }
}
fn extrema(x:i128) -> bool {
    match x {
        -170141183460469231731687303715884105728..0 => false,
        _ => true,
    }
}
fn maxima(x:u128) -> bool {
    match x {
        1..=340282366920938463463374607431768211455 => false,
        _ => true,
    }
}
fn transition(c:char) -> i32 {
    match c {
        ..='\u{d7ff}' => 1,
        '\u{e000}'.. => 2,
    }
}
fn code(c:char) -> i32 {
    match c {
        ..='\u{23}' => 2,
        'Ø' => 3,
        'λ'..'π' => 4,
        _ => 5,
    }
}
fn cycle(c:u8) {
    match c {
        1 | 4 => show(1),
        5..=8 | 11..=20 => show(2),
        _ => show(3),
    }
}
fn grouped(n:i32) {
    match n {
        x @ (1 | 2) => show(x),
        k @ (4..6 | 10..13) => show(k),
        _ => (),
    }
}
fn change(mut n:i32, c:bool, a:String) {
    let t=&mut n;
    match *t {
        1..4 => *t=0,
        11..42 => if c {take(a)},
        k => show(k),
    }
    show(*t);
}
