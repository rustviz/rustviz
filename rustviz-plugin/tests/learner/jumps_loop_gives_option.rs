fn main() {
    let mut tickets = vec![String::from("A1"), String::from("VIP7"), String::from("B2")];
    let vip = loop {
        let Some(ticket) = tickets.pop() else {
            break None;
        };
        if ticket.starts_with("VIP") {
            break Some(ticket);
        }
        println!("skipping {ticket}");
    };
    match vip {
        Some(ticket) => println!("found {ticket}"),
        None => println!("no vip"),
    }
    println!("{} left", tickets.len());
}
