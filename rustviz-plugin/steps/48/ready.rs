#![allow(unused)]

fn pair<'a>(a: &'a str, b: &'a str) -> &'a str { a }

fn read(mut x: String, mut y: String) {
    let r = pair(&x, &y);
    y.push_str({
        let copy = r;
        "!"
    });
    x.push_str("!");
}
