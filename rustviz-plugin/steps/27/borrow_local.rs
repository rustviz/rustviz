#![allow(unused)]

fn read(c: bool, x: String) {
    if c {
        let r = &x;
        number(r, {
            let n = 1;
            n
        });
    }
    take(x);
}

fn choice(c: bool, x: String) -> String {
    let r = &x;
    if c {
        let q = r;
        number(q, 2);
        x
    } else {
        x
    }
}

fn number(s: &String, n: i32) {}
fn take(s: String) {}
