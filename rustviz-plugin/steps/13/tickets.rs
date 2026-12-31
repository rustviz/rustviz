#![allow(unused)]

struct Ticket(u32);

fn pass(ticket: Ticket) -> Ticket {
    ticket
}

fn tickets(mut a: Ticket, b: Ticket) {
    let r = &a;
    let same = r;
    let first = a;
    a = b;
    first;
    pass(a);
}

fn coordinates(p: (i32, bool)) -> (i32, bool) {
    let q = p;
    q;
    p
}

fn onward(t: Ticket) {
    pass(pass(t));
}
