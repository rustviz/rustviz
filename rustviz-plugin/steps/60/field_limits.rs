#![allow(unused)]

struct Pair {
    x: i32,
    y: i32,
}

fn before(p: Pair) {
    println!("{}", p.x);
}

fn take(p: Pair) -> i32 {
    p.x
}

fn write(mut p: Pair) {
    p.x = 3;
}

fn lend(p: Pair) {
    let r = &p.x;
}

fn lend_mut(mut p: Pair) {
    let r = &mut p.x;
}

struct Text {
    body: String,
}

fn method(p: Text) -> usize {
    p.body.len()
}

#[repr(packed)]
struct Packed {
    n: u8,
}

fn packet(p: Packed) -> u8 {
    p.n
}

fn through(r: &Pair) {
    println!("{}", r.y);
}

fn unpack(p: Pair) {
    let Pair { x, .. } = p;
}

fn update(old: Pair) -> Pair {
    Pair { x: 4, ..old }
}

fn number(t: (i32, i32)) {
    println!("{}", t.0);
}

struct Two {
    left: Pair,
    right: Pair,
}

fn nested(p: Two) {
    println!("{}", p.left.x);
}

struct Label {
    text: &'static str,
}

fn holds(p: Label) {
    print!("{}", p.text);
}

fn make() -> Pair {
    Pair { x: 3, y: 4 }
}

fn temporary() {
    print!("{}", make().x);
}

fn size(n: i32) -> i32 {
    n
}

fn earlier(mut p: Pair) {
    println!("{} {}", p.x, size({
        let s = &mut p.y;
        *s
    }));
}

fn after(p: Pair) {
    print!("{}", p.y);
}
