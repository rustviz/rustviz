#![allow(unused)]

fn both<'a>(a: &'a str, b: &'a str) -> &'a str { a }

fn change(mut x: String, mut y: String) {
    let r = both(&x, &y);
    let mut copy = r;
    y =
        String::new();
    x =
        String::new();
}
