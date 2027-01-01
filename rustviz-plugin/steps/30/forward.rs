#![allow(unused)]

fn keep<'a>(a: &'a i32, b: &'a i32) -> &'a i32 { a }
fn see(p: &i32, t: ()) {}

fn wait(mut x: i32, mut y: i32) {
    let p = &x;
    see(keep(p, &y), {
        let k = 1;
    });
    y = 2;
    let q = p;
}

fn text(s: &str) -> &str { s }

fn from_caller(x: &str) -> &str {
    let r = text(x);
    return text(r);
}

fn literal<'a>(x: &'a str) -> &'a str { "fixed" }
