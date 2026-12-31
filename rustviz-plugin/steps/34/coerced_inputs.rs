#![allow(unused)]

fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

fn compare(mut x: String, mut y: String) {
    let r = longest(&x, &y);
    let q = r;
    println!("{q}");
    let moved = y;
}
