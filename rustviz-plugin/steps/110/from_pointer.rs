#![allow(unused)]

fn two(x: &i32, y: i32) {}

fn choose(m: bool, a: i32, b: i32) {
    let p = &b;
    two(p, if m { a } else { *p });
}

fn number(x: &i32) -> i32 { *x }

fn either(c: bool, a: i32, p: &i32) {
    two(p, match c {
        true => *p,
        false => number(&a),
    });
}

fn from_mut(c: bool, a: i32, p: &mut i32) {
    two(&a, if c { *p } else { 5 });
}
