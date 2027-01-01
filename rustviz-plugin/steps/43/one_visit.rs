#![allow(unused)]
fn read(s: &String) {}

fn two_names(c: bool, d: bool, s: String) {
    let r = &s;
    let q = r;
    if c {
        if d {
            match q { _ => () }
        }
    } else {
        read(r);
    }
}

fn earlier(c: bool, d: bool, s: String) {
    if c {
        let local = 1;
    }
    let r = &s;
    if d {
        match r { _ => () }
    }
}
