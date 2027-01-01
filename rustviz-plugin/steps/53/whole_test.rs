#![allow(unused)]

fn reverse(a: bool, b: bool) {
    if !(a == b) {}
}

fn first(a: bool, b: bool) {
    if !a == b {}
}

fn left(a: bool, b: bool) {
    if !a && b {}
}

fn right(a: bool, b: bool) {
    if a && !b {}
}

fn alone(a: bool, b: bool) -> bool {
    a || b
}

fn chain(n: Option<u8>) {
    if let Some(x) = n && x > 0 {
        println!("{x}");
    }
}

fn twice(a: bool) {
    if !!a {}
}
