#![allow(unused)]
fn start() -> String { String::new() }
fn take(s: String) {}

fn choose(c: bool, d: bool) {
    let s = if c {
        if d {
            start()
        } else {
            start()
        }
    } else {
        start()
    };
    take(s);
}
