//! Compiler inputs for the claim-layer tests. Compiled separately as a library.
fn touch(_: i32) {}
fn correlation(c: bool, x: &String, y: &String) {
    let r = if c { x } else { y };
    if c {
        touch(1)
    } else {
        touch(2)
    }
    println!("{r}");
}
fn insert() {
    let mut x: Option<i32> = None;
    x.insert(match x {
        Some(v) => v,
        None => 0,
    });
    match x {
        Some(_) => touch(1),
        None => touch(0),
    }
}
fn nested(a: bool, b: bool) {
    if a {
        if b {
            touch(1)
        }
    }
}
fn carbon(f: fn() -> bool, g: fn() -> bool) {
    loop {
        if f() {
            touch(1)
        } else {
            touch(0)
        }
        if g() {
            break;
        }
    }
}
fn loops(f: fn() -> bool) {
    loop {
        loop {
            if f() {
                break;
            }
            touch(1)
        }
        touch(2);
        if f() {
            break;
        }
    }
}
fn stroke(a: bool, b: bool) {
    touch(0);
    if a {
        touch(1)
    }
    if b {
        return;
    }
    touch(2)
}
enum Color {
    Red,
    Green,
}
fn exhaustive(x: Color) {
    match x {
        Color::Red => touch(1),
        Color::Green => touch(2),
    }
}
fn guards(x: Option<i32>) {
    let Some(v) = x else {
        touch(0);
        return;
    };
    touch(v)
}
fn spin(f: fn() -> bool) {
    loop {
        if f() {
            touch(1);
            break;
        }
    }
}
