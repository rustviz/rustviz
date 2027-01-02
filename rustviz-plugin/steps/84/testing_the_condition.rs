#![allow(unused)]
use std::assert as check;

fn ready(ticket: String) -> bool {
    !ticket.is_empty()
}

fn another_spelling(checked: bool) {
    check!(checked);
}

fn both_checks(open: bool, ticket: String) {
    assert!(open && ready(ticket));
}

fn either_check(open: bool, ticket: String) {
    assert!(open || ready(ticket));
}

fn checked_today(open: bool, ticket: String) {
    let stamp;
    assert!(
        open && {
            stamp = ticket;
            true
        }
    );
    println!("{stamp}");
}

fn a_mix(a: bool, b: bool, c: bool, d: bool) {
    assert!((a || b) && (c || d));
}

fn a_second_mix(a: bool, b: bool, c: bool, d: bool) {
    assert!((a && b) || (c && d));
}

fn two_together(a: bool, b: bool, c: bool) {
    assert!(!a || !(!b && c));
}

fn neither(a: bool, b: bool, c: bool) {
    assert!(!(a || b || c));
}

fn not_both(a: bool, b: bool) {
    assert!(!(a && b));
}

fn make() -> String {
    String::from("yes")
}

fn fresh(open: bool) {
    assert!(open && !make().is_empty());
}

fn early(open: bool) {
    assert!(!make().is_empty() || open);
}

fn always() {
    assert!(true);
}

fn never() {
    assert!(false);
}

fn same_line(a: bool, b: bool) {
    assert!(a); assert!(!b);
}

fn as_value(a: bool) {
    let check = assert!(a);
    println!("{check:?}");
}

fn result(a: bool) {
    assert!(a)
}

fn in_a_test(a: bool, b: bool) {
    if a && { assert!(b); b } {
        println!("{a}");
    }
}

fn in_a_group(a: bool, b: bool, c: bool) {
    assert!(
        a || {
            let copy = b && c;
            copy
        }
    );
}

fn changing(a: bool, mut title: String) {
    let name = &title;
    assert!(a || !name.is_empty());
    title.clear();
}

fn comparing(a: String, b: String) {
    assert!(a == b);
    println!("{a} {b}");
}

fn late(a: bool, b: bool) {
    assert!(
        a && {
            assert!(b);
            b
        }
    );
}

fn choice(a: bool, b: bool) {
    if a {
        assert!(b);
    } else {
        assert!(!b);
    }
}

fn checking_a_name(a: bool, b: String) {
    assert!(
        a && {
            let t = b;
            !t.is_empty()
        }
    );
}

fn taking_a_name(a: bool, b: String) {
    assert!(
        {
            let t = b;
            !t.is_empty()
        } || a
    );
}

fn trailing_comma(a: bool, b: bool, c: bool) {
    assert!((a && b) && c,);
}

fn a_second_ticket(open: bool, ticket: String) {
    assert!(open || ready(ticket));
    println!("Ready");
}

fn after_a_borrow(open: bool, mut title: String) {
    let printed = &title;
    assert!(open || !printed.is_empty());
    title.clear();
    println!("{title}");
}

fn check_an_answer() {
    assert!("book".parse::<i32>().is_err());
}

fn still_open(open: bool) {
    assert!(
        !make().is_empty()
    );
    println!("{open}");
}

fn ask_twice(open: bool) {
    assert_eq!(make(), "yes");
    assert!(make().is_empty());
    assert!(open || make().is_empty());
}

fn the_last_ticket(open: bool, ticket: String) {
    check!(open && ready(ticket));
    println!("Last ticket");
}

fn count_seats(seats: &[bool], i: usize) {
    assert!(seats[i]);
}

fn a_message(open: bool) {
    assert!(
        open && {
            println!("Open");
            true
        }
    );
}

fn a_row_of_tickets(open: bool, seats: &[i32]) {
    std::assert!(open && seats[0] > 0);
}
