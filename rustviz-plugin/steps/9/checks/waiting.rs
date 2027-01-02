#![allow(unused)]

fn set(u: ()) -> i32 { 10 }
fn id(n: i32) -> i32 { n }
fn g(n: i32, u: ()) -> i32 { n }
fn a(mut x: i32) { x = x + set(x = 5); }
fn b(mut x: i32) { x += set(x = 5); }
fn c(mut x: i32) { g(x + 1, x = 5); }
fn d(mut x: i32) { (x + 1) * { x = 5; x }; }
fn e(mut x: i32) { g(id(x + 1), x = 5); }
fn f(mut x: i32) { x += x + set(x = 5); }
fn visible(mut x: i32) { g(x, x = 5); }
fn local(mut x: i32) { let v = x + 1; g(v, x = 5); }
fn direct(mut x: i32) { x = x + 1; }
fn shadow(x: i32) -> i32 { x + { let mut x = 4; x = 5; 1 } }
fn expired() -> i32 { ({ let x = 4; x + 1 }) * 2 }
fn before_close() -> i32 { let y = { let x = 4; x + 1 }; y }
fn inc(n: i32) -> i32 { n + 1 }
fn through_close() { let z = inc({ let y = 3; y + 1 }); }
