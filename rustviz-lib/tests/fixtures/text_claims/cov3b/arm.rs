#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    if flag {
        drop(pair.0 .0);
    } else {
        drop(pair.0 .0);
    }
    missing();
    assert_eq!(pair.0 .1, "z");
    pair.0 .0 = "c".to_owned();
    restored();
    assert_eq!(pair.0 .0, "c");
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    let r = if flag { &owner } else { &owner };
    let wrong = if flag { &owner } else { &other };
    seen();
    consume(r);
    assert_eq!(*wrong, if flag { 7 } else { 9 });
}
