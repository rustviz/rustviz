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

fn phases() {
    let mut x = 1;
    x = 2;
}
fn complement(x: u8, s: String) {
    match x {
        0 => drop(s),
        1 => drop(s),
        _ => (),
    }
}
fn bypass(a: bool, b: bool, s: String) {
    if a {
        if b {
            drop(s);
        }
    } else {
        drop(s);
    }
}
fn early(mut x: i32, c: bool, f: fn() -> bool) {
    let y = x;
    loop {
        if f() {
            x = 2;
            break;
        }
        if f() {
            break;
        }
    }
    if c {
        let z = x;
    }
}
fn latch(f: fn() -> u8) {
    loop {
        match f() {
            0 => continue,
            1 => touch(1),
            _ => break,
        }
    }
}
fn forever() {
    loop {}
}
enum Void {}
enum Maybe {
    Empty,
    Dead(Void),
    Live,
}
fn imaginary(x: Maybe, y: Void) {
    match x {
        Maybe::Empty => touch(1),
        Maybe::Dead(_) => match y {},
        Maybe::Live => touch(2),
    }
}
fn uninhabited(x: Option<Void>, y: Void) {
    match x {
        Some(_) => match y {},
        None => touch(2),
    }
}
fn join(c: bool) -> i32 {
    let mut x = 1;
    if c {
        x = 2;
    } else {
        x = 3;
    }
    x
}
fn many(
    c0: bool,
    c1: bool,
    c2: bool,
    c3: bool,
    c4: bool,
    c5: bool,
    c6: bool,
    c7: bool,
    c8: bool,
    c9: bool,
    c10: bool,
    c11: bool,
    c12: bool,
    c13: bool,
    c14: bool,
    s: String,
) {
    if c0 {}
    if c1 {}
    if c2 {}
    if c3 {}
    if c4 {}
    if c5 {}
    if c6 {}
    if c7 {}
    if c8 {}
    if c9 {}
    if c10 {}
    if c11 {}
    if c12 {}
    if c13 {}
    if c14 {}
    drop(s);
}
fn diamonds(f: fn() -> bool, c: bool) {
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if f() {}
    if c {
        touch(1);
    }
    loop {
        if f() {
            break;
        }
    }
}
fn copied(c: bool) {
    let t = c;
    if c {
        touch(1)
    } else {
        touch(2)
    }
    if t {
        touch(3)
    } else {
        touch(4)
    }
}
fn excluded(c: u8) {
    if let 7 = c {
        touch(1)
    } else {
        touch(2)
    }
    if let 7 = c {
        touch(3)
    } else {
        touch(4)
    }
}
fn skip_arm(c: bool) -> i32 {
    let mut x = 1;
    if c {
        x = 2;
    }
    x
}
fn latch_name(a: bool, b: bool, c: bool, s: String) {
    while a {
        if b {
            drop(s);
            break;
        }
        if c {
            continue;
        }
        break;
    }
}
fn multi(f: fn() -> u8, h: fn() -> bool) {
    loop {
        match f() {
            0 => while h() {},
            1 => touch(1),
            _ => break,
        }
    }
}
fn returns() {
    return;
}
fn results(s: String, make: fn() -> String) {
    let t = make();
    drop(t);
    drop(s);
}
fn checker(c: bool, mut x: String, y: String) {
    let r = if c { &x } else { &y };
    println!("{r}");
}
fn fields(p: (u32, u32)) {
    let x = p.0;
    let y = p.1;
}
fn old(mut x: i32, c: bool, f: fn() -> i32, s: String) {
    if c {
        x = f()
    } else {
        x = f()
    };
    touch(x);
    drop(s)
}
fn reentry(c: fn() -> bool) {
    let mut x = 0;
    loop {
        x = 1;
        if c() {
            touch(x);
            break;
        }
        let r = &mut x;
        *r = 2;
    }
}
fn truncated(mut c: bool) {
    loop {
        if c {
            c = false;
        }
    }
}
fn resets() {
    let mut x;
    loop {
        let mut b = true;
        while b {
            b = false;
        }
        x = 1;
    }
}
enum Tags {
    A = 1,
    B = 7,
    C = 19,
}
fn tag_tests(e: Tags) -> i32 {
    if let Tags::A = e {
        return 1;
    }
    if let Tags::B = e {
        return 2;
    }
    if let Tags::C = e {
        return 3;
    }
    4
}
fn replaced(mut p: (i32, i32)) {
    touch(p.0);
    p.0 = 7;
    touch(p.0);
}
fn calls() {
    let s = String::from("a");
    touch(1);
    drop(s);
}

#[derive(Copy, Clone)]
enum CopiedTags {
    A,
    B,
    C,
}
fn excluded_copy(mut x: CopiedTags) -> i32 {
    let _p = &mut x;
    let e = x;
    if let CopiedTags::A = e {
        return 1;
    }
    if let CopiedTags::B = e {
        return 2;
    }
    if let CopiedTags::C = e {
        return 3;
    }
    4
}
fn counted(x: i32) {
    touch(x);
    let mut i = 0;
    while i < 3 {
        i += 1;
    }
    touch(x);
}
fn again(t: fn() -> bool, s: String) {
    loop {
        if t() {
            break;
        }
    }
    drop(s)
}
fn label_loop(t: fn() -> bool) {
    loop {
        touch(0);
        if t() {
            touch(1);
        } else {
            touch(2);
        }
    }
}
#[cfg(target_arch = "x86_64")]
fn outputs(c: bool) -> i32 {
    let mut x = 1;
    let y: i32;
    if c {
        unsafe { std::arch::asm!("xor {0:e}, {0:e}", "xor {1:e}, {1:e}", out(reg) x, out(reg) y) }
    } else {
        x = 2;
        y = 0;
    }
    x + y
}
fn uniform(c: bool) -> i32 {
    let x = 1;
    if c {
        touch(1)
    } else {
        touch(2)
    }
    x
}
