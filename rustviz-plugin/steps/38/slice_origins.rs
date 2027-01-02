#![allow(unused)]

fn either<'a>(a: &'a String, b: &'a String) -> &'a String { b }
fn as_str(s: &String) -> &str { "elsewhere" }

fn compare(mut x: String, mut y: String) {
    let p = either(&x, &y);
    let a = p.as_str();
    let b = as_str(p);
    println!("{a} {b}");
    y.push_str("!");
    x.push_str("?");
}
