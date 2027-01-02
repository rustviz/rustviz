#![allow(unused)]

fn earlier(m: bool, i: i32, a: String, b: String) {
    let mut p = a.as_str();
    let q = match i {
        0 => &b,
        _ => p.trim(),
    };
    p = if m { a.trim() } else { q };
    println!("{q}");
}

fn later(a: String, b: String) {
    let mut p = b.as_str();
    let q = p.trim();
    p = a.trim();
    println!("{q}");
}

fn before(a: String, b: String) {
    let mut p = b.as_str();
    let q = p.trim();
    println!("{q}");
    p = a.trim();
}

fn other(a: String, b: String) {
    let mut p = b.as_str();
    let q = b.trim();
    p = a.trim();
    println!("{q}");
}

fn again(a: String, b: String, c: bool) {
    let mut p = b.as_str();
    let q = p.trim();
    p = a.trim();
    if c {
        println!("{q}");
    }
}
