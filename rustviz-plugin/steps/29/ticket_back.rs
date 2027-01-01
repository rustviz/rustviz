#![allow(unused)]
struct Ticket(u8);

fn change(n: u8, mut s: Ticket, t: Ticket, u: Ticket) {
    let r = &s;
    s = match n {
        0 => t,
        1 => s,
        _ => u,
    };
}

fn replace(c: bool, mut s: Ticket, t: Ticket, u: Ticket) {
    let r = &s;
    s = if c { t } else { u };
}
