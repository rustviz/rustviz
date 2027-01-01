#![allow(unused)]

fn check(value: bool, other: ()) {}

fn pair(first: bool, second: bool) {}

fn change(b: &mut bool) -> bool {
    *b = true;
    true
}

fn right(a: bool, mut b: bool) {
    check(a && b, b = false);
}

fn left(mut a: bool, b: bool) {
    check(a || b, a = false);
}

fn test(a: bool, mut b: bool) {
    if (a || b) && { b = false; true } {}
}

fn later(a: bool, c: bool, mut n: usize) {
    pair(a && n > 0, c || { n = 1; true });
}

fn by_address(a: bool, mut b: bool) {
    pair(a && !b, change(&mut b));
}

fn saved(a: bool, mut b: bool) {
    let ready = a && b;
    check(ready, b = false);
}

fn same_name(a: bool, b: bool) {
    check(a && b, { let mut b = true; b = false });
}

fn own_value(a: bool, mut b: bool) {
    b = a && b;
}

fn ordinary(a: bool, mut b: bool) {
    let ready = a && b;
    b = false;
}
