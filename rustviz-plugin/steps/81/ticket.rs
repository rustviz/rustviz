#![allow(unused)]
struct Ticket(u32);
struct Book(String);

fn current(ticket: &Ticket) -> bool { true }
fn available(book: &Book) -> bool { true }
fn ticket(n: u32) -> Ticket { Ticket(n) }

fn check_ticket(c: bool, n: u32) {
    if c && current(&ticket(n)) {
        let today = n;
    }
}

fn check_book(c: bool) -> bool {
    c || available(&Book(String::from("Rust")))
}

fn new_ticket(c: bool, n: u32) -> bool {
    c && current(&Ticket(n))
}
