#![allow(unused)]
fn take(s: String) {}

fn give(c: bool, a: String, b: String) {
    let s: String;
    match s {
        _ => {
            if c {
                s = a;
            } else {
                s = b;
            }
        }
    }
    take(s);
}
