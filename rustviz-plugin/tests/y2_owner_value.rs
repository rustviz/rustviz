#![allow(dead_code, unused_variables, unused_must_use)]
// MIR and independent needs_drop/Copy witnesses are in the Y2 report.
fn conditional_resource(flag: bool) {
    let mut owned = String::from("owned");
    let mut other = String::from("other");
    let borrow = if flag { &mut owned } else { &mut other };
    borrow.push('!');
    println!("{owned} {other}");
}
fn conditional_value<T>(mut value: T, mut other: T, flag: bool) {
    let borrow = if flag { &mut value } else { &mut other };
    std::hint::black_box(borrow);
    drop(value); drop(other);
}
struct Plain(i32);
fn controls(flag: bool) {
    conditional_value(Plain(1), Plain(2), flag);
    conditional_value(1, 2, flag);
    let a = String::from("a");
    let b = String::from("b");
    let mut slot = &a;
    let borrow = if flag { &mut slot } else { return };
    *borrow = &b;
    println!("{slot}");
}
fn moved_slant(flag: bool) {
    let value = String::from("moved");
    if flag {
        drop(value);
    } else {
        std::hint::black_box(value);
    }
}
fn closure_resource() {
    let value = String::from("captured");
    std::hint::black_box(move || value);
}
