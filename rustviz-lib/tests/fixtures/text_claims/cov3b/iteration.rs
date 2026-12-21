#![allow(unused_variables, unused_assignments, unused_mut)]
include!("checks.inc");
fn partial(flag: bool) {
    let mut pair = (("a".to_owned(), "z".to_owned()), 1);
    for turn in 0..3 {
        drop(pair.0 .0);
        missing();
        assert_eq!(pair.0 .1, "z");
        pair.0 .0 = "c".to_owned();
        restored();
        assert_eq!(pair.0 .0, "c");
    }
}
fn references(flag: bool) {
    let owner = 7u32;
    let other = 9u32;
    for turn in 0..3 {
        let r = &owner;
        let wrong = if turn == 0 { &owner } else { &other };
        seen();
        consume(r);
        assert_eq!(*wrong, if turn == 0 { 7 } else { 9 });
    }
}
