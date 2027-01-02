#![allow(unused)]
fn take(s: String) {}

fn send(n: u8, x: String, y: String, z: String) {
    take(match n {
        0 => {
            let b = x;
            y
        }
        1 => x,
        _ => z,
    });
}
