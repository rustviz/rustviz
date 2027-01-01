#![allow(unused)]
fn number(n: u8) {}

fn direct(c: bool, d: bool) {
    number(if c { if d { 1 } else { 2 } } else { 3 });
}

fn in_sum(c: bool) {
    number(1 + if c { 1 } else { 2 });
}

fn block(c: bool) {
    number({ match c { true => 1, false => 2 } });
}

fn unit(x: ()) {}

fn nothing(c: bool) {
    unit(if c {});
}

fn change(c: bool, p: &mut i32) {
    if c { *p = 1; }
}

fn delayed(c: bool, a: String) {
    let r;
    if c { r = &a; }
}
