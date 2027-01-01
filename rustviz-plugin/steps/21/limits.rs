#![allow(unused)]

fn before(x: String) {}

fn many(c: bool) {
    if c {}
    if c {}
    if c {}
    if c {}
    if c {}
    if c {}
    if c {}
}

fn looping(c: bool) {
    while c {}
}

fn after(c: bool, x: String) {
    if c {
        let kept = x;
    }
}
