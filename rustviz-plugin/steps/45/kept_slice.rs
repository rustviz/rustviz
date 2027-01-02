#![allow(unused)]

fn pair<'a>(a: &'a str, b: &'a str) -> &'a str { a }

fn reserve(mut x: String, mut y: String) {
    let r = pair(&x, &y);
    let copy = r;
    y.push_str({
        let part = copy;
        "!"
    });
    x.push_str("!");
    let fresh = y.as_str();
}
