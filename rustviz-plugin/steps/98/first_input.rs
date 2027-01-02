#![allow(unused)]

fn first<'a>(x: &'a String, y: &String) -> &'a String {
    x
}

fn read(c: bool, a: String) {
    let p = &a;
    let q = &a;
    let x = if c { p } else { q };
    first(x, p);
}
