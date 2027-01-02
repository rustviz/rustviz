#![allow(unused)]
fn reversed(c: bool) {
    if !c {}
}

fn earlier(c: bool) {
    let b = !c;
    if b {}
}

fn string(s: String) {
    if s == "ready" {}
}

fn method(s: String) {
    if s.is_empty() {}
}

fn calculation(c: bool) -> u8 {
    2 + if c { 1 } else { 0 }
}

fn surprise(n: u8) {
    match n { 1 => (), _ => unreachable!() }
}

fn number(n: u8) {
    if n > 3 {}
}
