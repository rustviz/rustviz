#![allow(unused, irrefutable_let_patterns)]

fn read(p: Option<String>, s: String) {
    if let None = p { let t = s; }
}

fn bind(p: Option<String>) {
    if let Some(text) = p {}
}

fn mention() {
    let n: u8;
    if let _ = n {}
}

fn chain(a: u8, b: u8) {
    if let 0 = a && let 1 = b {}
}

fn alternatives(c: char) {
    if let 'a' | 'b' = c {}
}

fn tail(n: u8, x: String, y: String) -> String {
    if let 0 = n { x } else { y }
}
