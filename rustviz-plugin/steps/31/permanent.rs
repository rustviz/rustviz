#![allow(unused)]

fn fixed(x: &String) -> &'static str { "fixed" }
fn text<'a>() -> &'a str { "ready" }
fn keep(s: &'static str) -> &'static str { s }

fn use_it(x: String) {
    let a = fixed(&x);
    let moved = x;
    let b = keep(a);
    let c = keep(text());
    println!("{b} {c}");
}
