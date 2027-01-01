#![allow(unused)]

fn two(c: bool, mut x: i32) {
    if c { x = 1; if true {} } else { if false {} }
}
