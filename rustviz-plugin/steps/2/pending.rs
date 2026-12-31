#![allow(unused)]

fn pick(first: String, set: (), last: String) -> String {
    last
}

fn pending(mut x: String, y: String) -> String {
    let z: String;
    z = pick(x, x = y, x);
    z
}

fn replace(mut x: String, y: String) {
    x = x;
    x = y;
    x;
}
