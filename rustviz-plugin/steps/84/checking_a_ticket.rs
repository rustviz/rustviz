#![allow(unused)]

#[derive(Debug, PartialEq)]
struct Ticket(i32);

#[derive(Debug, PartialEq)]
struct Price {
    adult: i32,
    child: i32,
}

#[derive(Debug)]
struct Seat;

fn checking_a_ticket(sold: Ticket) {
    assert_eq!(sold, Ticket(7));
}

fn checking_the_number(sold: Ticket, n: i32) {
    assert_eq!(sold, Ticket(n));
}

fn a_choice(answer: Option<i32>) {
    assert_eq!(answer, Some(1 + 2));
    assert_ne!(answer, None);
}

fn the_price(p: Price) {
    assert_eq!(p, Price { child: 8, adult: 15 });
}

fn two_numbers(p: (i32, i32)) {
    assert_eq!(p, (8, 15));
}

fn missing(answer: Result<String, ()>) {
    assert_eq!(answer, Err(()));
}

fn present(answer: Result<i32, String>) {
    assert_eq!(answer, Ok(4));
}

fn paying(answer: Result<String, ()>) {
    assert_eq!(answer, Ok(String::from("paid")));
}

fn showing_the_number() {
    println!("{:?}", Some(Some(1 + 2)));
}

fn with_a_local(n: i32) {
    println!("{:?}", (Some(3), n));
}

fn no_ticket() {
    println!("{:?} {:?}", None::<String>, Some("book"));
}

fn two_units() {
    println!("{:?} {:?}", (), Some(()));
}

fn check(t: &Ticket) {}

fn choosing(a: bool, sold: &Ticket) {
    check(if a { sold } else { &Ticket(1) });
}

fn borrow() {
    let t = &Ticket(1);
    let s = &Seat;
    println!("{t:?} {s:?}");
}

fn together() {
    let pair = (&Ticket(1), &Ticket(2));
    println!("{pair:?}");
}

fn borrow_a_price() {
    let price = &Price { child: 4, adult: 9 };
    println!("{price:?}");
}

fn two_seats(open: bool) -> &'static (i32, i32) {
    if open { &(1, 2) } else { &(4, 5) }
}

fn print_the_price() {
    println!("{:?}", (
        (
            (1),
            -2,
        )
    ));
}
