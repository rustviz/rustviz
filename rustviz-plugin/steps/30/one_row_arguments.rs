#![allow(unused)]
fn two(a: u8, b: u8) {}

fn equal(c: bool, d: bool) {
    two(if c { 1 } else { 1 }, if d { 1 } else { 1 });
}

fn same_name(c: bool, d: bool, n: u8) {
    two(if c { n } else { n }, if d { n } else { n });
}
