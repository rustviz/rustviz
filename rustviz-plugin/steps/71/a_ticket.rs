#![allow(unused)]

struct Ticket(u8);

fn enter(pass: Ticket) {}

fn twice(c: bool, mut pass: Ticket, spare: Ticket) {
    enter(pass);
    if c {
        pass = spare;
    }
    ()
}
