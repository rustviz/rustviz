#![allow(unused)]

struct Ticket;

impl Ticket {
    fn show(&self, byte: &u8, done: ()) {}
}

fn wait(t: Ticket, p: &mut u8) {
    t.show(p, {

    });
}
