#![allow(unused)]

struct Ticket(u32);

fn inspect(ticket: &Ticket) {}

fn stamp(ticket: &mut Ticket) {}

fn replace(mut pass: Ticket) {
    let old = &pass;
    inspect(old);
    stamp(&mut pass);
    let current = &pass;
    inspect(current);
}

fn soften(ticket: &mut Ticket) {
    inspect(ticket);
    stamp(ticket);
}

fn wait(x: &mut Ticket, n: usize) {}

fn hidden(mut x: Ticket, y: Ticket) {
    wait(&mut x, {
        let x = y;
        inspect(&x);
        1
    });
    inspect(&x);
}

fn stack() {
    let mut bag: Vec<Ticket> = vec![];
    bag.push(Ticket(1));
    let spare = Ticket(2);
    bag.push(spare);
}
