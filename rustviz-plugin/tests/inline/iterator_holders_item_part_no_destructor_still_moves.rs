struct Ticket(u32);

fn f(items: Vec<(Ticket, u32)>) {
    for (ticket, number) in items {
        drop(ticket);
        drop(number);
        drop(number);
    }
}
