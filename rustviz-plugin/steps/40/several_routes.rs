#![allow(unused)]

fn pair<'a>(a: &'a u8, b: &'a u8) -> &'a u8 { a }
fn last<'b>(a: &u8, b: &'b u8) -> &'b u8 { b }

fn routes(x: u8, y: u8) {
    let a = &x;
    let b = &y;
    let p = pair(a, b);
    last(p, b);
}
