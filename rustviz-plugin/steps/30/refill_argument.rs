#![allow(unused)]
fn pair(a: String, b: String) {}

fn refill(c: bool, mut s: String, t: String, u: String) {
    pair(
        if c { s } else { t },
        {
            s = u;
            s
        },
    );
}
