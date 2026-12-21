#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    std::hint::black_box(pair.0 .0);
    missing();
    assert_eq!(pair.0 .1, "z");
    pair.0 .0 = String::from("c");
    restored();
    assert_eq!(pair.0 .0, "c");
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    let copy = &owner;
    let r = copy;
    let wrong = std::hint::black_box(&other);
    seen();
    consume(r);
    assert_eq!(*wrong, 9);
}
