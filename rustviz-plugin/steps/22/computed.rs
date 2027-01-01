#![allow(unused)]
fn take(s: String) {}
fn id(n: i32) -> i32 { n }
fn ready(a: String) -> bool { true }

fn moving(a: String, b: String) {
    match ready(a) {
        false => (),
        _ => take(b),
    }
    ()
}

fn block(n: i32, s: String, t: String) {
    match {
        let h = t;
        id(n) + 1
    } {
        0 => {
            take(s);
        }
        _ => {}
    }
    ()
}
