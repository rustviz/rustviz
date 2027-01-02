#![allow(unused)]

fn reference(s: &String) {}
fn branch(b: bool) -> i32 { if b { 1 } else { 2 } }
fn again(x: i32) { let x = x; }
fn block() -> i32 { { 1 } }

fn erased() {
    #[cfg(any())]
    let gone = 1;
}

macro_rules! forward { ($v:expr) => { $v } }
fn forwarded() -> i32 { forward!(2) }

const TEXT: &str = "a";
fn named() -> String { String::from(TEXT) }

fn fine() -> String { String::from("#![ ] ! // rustviz: skip") }
