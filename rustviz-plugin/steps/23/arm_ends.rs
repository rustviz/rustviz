#![allow(unused)]
fn take(x: String) {}

fn keep(c: bool, x: String, y: String, t: String) {
    let z = if c {
        let local = t;
        x
    } else {
        let local = x;
        y
    };
    take(z);
}

fn return_one(b: bool, x: String, y: String) -> String {
    if b {
        let other = y;
        x
    } else {
        let other = x;
        y
    }
}
