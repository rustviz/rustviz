#![allow(unused)]
fn take(s: String) {}

fn inside(c: bool, a: String, b: String) {
    match (
        a
    ) {
        (_) => {
            match b { _ => if c { take(a); } }
        }
    }
    ;
    take(b)
}
