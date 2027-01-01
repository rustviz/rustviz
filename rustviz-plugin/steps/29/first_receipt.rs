#![allow(unused)]
fn binding(c: bool, t: String, x: String, u: String) {
    let s = if c {
        let b = u;
        t
    } else {
        x
    };
}

fn assignment(c: bool, t: String, x: String, u: String) {
    let s;
    s = if c {
        let b = u;
        t
    } else {
        x
    };
}
