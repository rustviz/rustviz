#![allow(unused)]
fn same(c: bool, mut x: String) {
    let r = &x;
    if c { change(&mut x); } else { x.push_str("!"); }
}

fn different(c: bool, mut x: String) {
    let r = &x;
    if c {
        x.push_str("!");
    } else {
        change(&mut x);
    }
}

fn change(s: &mut String) {}
