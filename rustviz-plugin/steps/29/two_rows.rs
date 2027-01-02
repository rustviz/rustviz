#![allow(unused)]
fn title(c: bool, mut x: String) {
    let r = &x;
    if c {
        x =
            x.clone();
    }
}

fn number(mut n: u8, m: u8) {
    let r = &n;
    n =
        m;
}
