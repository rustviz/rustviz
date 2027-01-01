#![allow(unused)]

fn operand(c: bool, mut s: String, t: String, u: String) {
    let r = &s;
    s = (
        if c {
            t
        } else {
            u
        }
    );
    let last = s;
}

fn whole(c: bool, mut s: String, t: String, u: String) {
    let r = &s;
    (s =
        if c {
            t
        } else {
            u
        }
    );
    let last = s;
}
