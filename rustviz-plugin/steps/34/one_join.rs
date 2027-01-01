#![allow(unused)]

fn first(c: bool) {
    let n = if c {
        1
    } else {
        2
    };
}

fn next(mut c: bool) {
    c = if c {
        false
    } else {
        true
    };
}
