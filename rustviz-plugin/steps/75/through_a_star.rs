#![allow(unused)]

fn id(i: i32) -> i32 { i }

fn store(out: &mut i32, c: bool) {
    let value;
    value = id(if c { 1 } else { 2 });
    *out = id(if c { 1 } else { 2 });
}

fn local(c: bool) {
    let value;
    value = id(if c { 1 } else { 2 });
}
