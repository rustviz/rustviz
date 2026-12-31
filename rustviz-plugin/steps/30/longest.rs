#![allow(unused)]

fn longest<'a>(x: &'a String, y: &'a String) -> &'a String {
    if x.len() > y.len() { x } else { y }
}

fn caller(mut x: String, mut y: String) {
    let r = longest(&x, &y);
    let q = r;
    println!("{q}");
    y = String::from("another");
    let end = x;
}

fn replace(mut x: String, y: String) {
    let z = longest(&x, &y);
    x = y;
}
