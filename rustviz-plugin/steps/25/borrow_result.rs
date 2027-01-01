#![allow(unused)]
fn take(s: String) {}

fn which(c: bool, x: String, y: String) {
    let z = if c {
        x.clone()
    } else {
        y
    };
    take(x);
    take(z);
}

fn result(c: bool, a: String, b: String) -> String {
    if c { a } else { b.clone() }
}
