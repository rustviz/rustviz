#![allow(unused)]
fn pair(a: String, b: String) {}

fn choose(c: bool, d: bool, x: String, y: String, u: String, v: String) {
    pair(
        if c { x } else { y },
        if d { u } else { v },
    );
}
