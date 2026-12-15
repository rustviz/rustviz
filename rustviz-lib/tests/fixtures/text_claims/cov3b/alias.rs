#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    let alias = &mut pair.1;
    *alias += 1;
    drop(pair.0 .0);
    missing();
    assert_eq!(pair.0 .1, "z");
    pair.0 .0 = "c".to_owned();
    restored();
    assert_eq!(pair.0 .0, "c");
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    let r = &owner;
    let mut wrong = &owner;
    let alias = &mut wrong;
    *alias = &other;
    seen();
    consume(r);
    assert_eq!(*wrong, 9);
}
