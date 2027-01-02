#![allow(unused)]
fn read(n: &i32) {}

fn two_calls(c: bool, a: i32, b: i32) {
    let x = &a;
    let p = if c { &a } else { &b };
    read(x);
    read(p);
}

fn in_the_inputs(c: bool, mut a: Vec<usize>, b: Vec<usize>) {
    let p = if c { &a } else { &b };
    a.push(p.len());
}

fn new_read(c: bool, mut a: i32, mut b: i32, mut t: i32) {
    let r;
    if c {
        r = &mut a;
    } else {
        r = &mut b;
    }
    *r += 1;
    t += a;
    b = 3;
}
