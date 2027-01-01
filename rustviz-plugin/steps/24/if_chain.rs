#![allow(unused)]
fn take(s: String) {}

fn digits(n: u8, x: String, y: String) {
    if let 0 = n {
        take(x)
    } else if let 1 = n {
        take(y)
    }
}

fn again(c: bool, x: String) {
    if let true = c {
        if let false = c {
            take(x);
        }
    }
}
