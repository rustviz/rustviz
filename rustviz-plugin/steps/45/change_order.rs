#![allow(unused)]

struct Ticket(u8);

fn both<'a>(x: &'a Ticket, y: &'a Ticket) -> &'a Ticket { x }

fn change(mut x: Ticket, y: Ticket) {
    let r = both(&x, &y);
    x = y;
}

fn reverse(mut x: Ticket, y: Ticket) {
    let r = both(&y, &x);
    x = y;
}
