#![allow(unused)]

fn set(out: &mut i32, on: bool) {
    *out = if on { 1 } else { 0 };
}

fn step(out: &mut i32, reset: bool) {
    *out = match reset {
        true => 0,
        false => *out + 1,
    };
}

fn keep(out: &mut i32, clear: bool) {
    *out = if clear { 0 } else { *out };
}
