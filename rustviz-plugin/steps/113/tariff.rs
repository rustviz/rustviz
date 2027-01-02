#![allow(unused)]

enum Ticket {
    Pair(String, String),
    Single(String),
    Empty,
}

fn show(s: &String) {}
fn take(s: String) {}

fn one(ticket: Ticket) {
    if let Ticket::Pair(left, _) = ticket {
        take(left);
    }
}

fn both(ticket: Ticket) {
    match ticket {
        Ticket::Pair(x, y) => {
            take(x);
            take(y);
        }
        Ticket::Single(s) => take(s),
        Ticket::Empty => (),
    }
}

fn extra(ticket: Ticket, c: bool) {
    if c {
        match ticket {
            Ticket::Pair(x, _) => take(x),
            Ticket::Single(s) => take(s),
            Ticket::Empty => (),
        }
    }
}

fn entire(mut ticket: Ticket, next: Ticket) {
    if let Ticket::Pair(ref a, ref b) = ticket {
        show(b);
        show(a);
    }
    ticket = next;
}

fn replace(mut ticket: Ticket) {
    if let Ticket::Pair(_, take_me) = ticket {
        ticket = Ticket::Empty;
        take(take_me);
    }
}

fn two_tests(mut ticket: Ticket) {
    if let Ticket::Single(_) = ticket {
        if let Ticket::Pair(x, _) = ticket {
            ticket = Ticket::Empty;
            take(x);
        }
    }
}

fn two_moves(mut ticket: Ticket) {
    if let Ticket::Single(_) = ticket {
        if let Ticket::Pair(x, _) = ticket {
            ticket = Ticket::Empty;
            take(x);
        }
    } else if let Ticket::Pair(_, y) = ticket {
        ticket = Ticket::Empty;
        take(y);
    }
}
