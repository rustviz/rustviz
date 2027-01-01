#![allow(unused)]

fn middle(n: u8, mut x: String) {
    let r = &x;
    let q = &x;
    match n {
        2 => show(q),
        0 => {
            x.push_str("!");
        }
        _ => show(r),
    }
}

fn show(s: &String) {}
