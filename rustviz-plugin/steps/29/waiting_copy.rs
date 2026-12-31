#![allow(unused)]
fn waiting(c: bool, x: String) {
    let r = &x;
    let q = r;
    let p = q;
    if c {
        show(p, {
            let n = 1;
            n
        });
    }
}

fn show(s: &String, n: i32) {}
