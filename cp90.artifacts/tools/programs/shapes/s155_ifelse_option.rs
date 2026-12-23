fn next_ticket(waiting: Option<String>, open: bool) -> String {
    let mut ticket = waiting;
    if open {
        println!("open");
    } else {
        ticket = None;
    }
    let name = ticket.unwrap_or_default();
    println!("next: {name}");
    name
}
