#![allow(unused)]

fn id(s: &String) -> &String { s }
fn pass(s: &String) -> &str { s }
fn via(s: &String) -> &str { id(s) }
fn first(s: &str) -> &str { s }

fn relay(mut s: String) {
    let v = first(id(&s));
    let p = &s;
    let w = first(p);
    println!("{v} {w}");
    let moved = s;
}
