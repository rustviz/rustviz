#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    let f = move || drop(pair.0 .0);
    f();
    missing();
    assert_eq!(pair.0 .1, "z");
    pair.0 .0 = (|| "c".to_owned())();
    restored();
    assert_eq!(pair.0 .0, "c");
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    let holder = ((&owner,),);
    let r = holder.0 .0;
    let f = || &other;
    let wrong = f();
    seen();
    consume(r);
    assert_eq!(*wrong, 9);
}
