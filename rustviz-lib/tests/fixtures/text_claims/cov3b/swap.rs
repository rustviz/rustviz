#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    let mut replacement = "c".to_owned();
    drop(pair.0 .0);
    missing();
    assert_eq!(pair.0 .1, "z");
    pair.0 .0 = "b".to_owned();
    std::mem::swap(&mut pair.0 .0, &mut replacement);
    restored();
    assert_eq!(pair.0 .0, "c");
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    let r = ((&owner,),).0 .0;
    let mut wrong = &owner;
    let mut right = &other;
    std::mem::swap(&mut wrong, &mut right);
    seen();
    consume(r);
    assert_eq!(*wrong, 9);
}
