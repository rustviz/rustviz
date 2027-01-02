#![allow(unused)]
fn id(value: bool) -> bool { value }

fn test(c: bool) {
    if id(if c { true } else { false }) {}
}

fn assign(c: bool, mut b: bool) {
    b = id(if c { true } else { false });
}

fn done(c: bool, mut b: bool) {
    let done = b = id(if c { true } else { false });
}

fn both(c: bool, mut b: bool) {
    b = id(if c { true } else { false });
    let done = b = id(if c { true } else { false });
}
