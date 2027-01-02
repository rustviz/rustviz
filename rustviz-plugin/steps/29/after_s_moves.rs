#![allow(unused)]
fn keep(s: String, n: u8) -> String { s }

fn wait(c: bool, mut s: String) {
    s = if c {
        keep(s, {
            0
        })
    } else {
        s
    };
}
