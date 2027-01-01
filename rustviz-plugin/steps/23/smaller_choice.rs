#![allow(unused)]
fn take(s: String) {}

fn choose(n: u8, c: bool, x: String, y: String, t: String) {
    let z = match n {
        1 => if c { x } else { y },
        2 => y,
        _ => t,
    };
    take(z);
}

fn inside(b: bool, c: bool, x: String, y: String) {
    let z = if b {
        let w = if c { x } else { y };
        w
    } else {
        x
    };
    take(z);
}
