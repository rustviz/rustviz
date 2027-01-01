#![allow(unused)]

struct Ticket;

impl Ticket {
    fn look(&self, other: &Self, ready: ()) {}
}

fn wait(t: Ticket) {
    let p = &t;
    p.look(p, {

    });
}

fn later(t: Ticket) {
    let p = &t;
    p.look(p, {

    });
    let q = p;
}
