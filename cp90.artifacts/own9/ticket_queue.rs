struct Ticket {
    id: u32,
    note: Option<String>,
}

fn handle(ticket: Ticket) -> Result<u32, Ticket> {
    if ticket.id % 2 == 0 {
        return Err(ticket);
    }
    match ticket.note {
        Some(note) => println!("{}: {}", ticket.id, note),
        None => println!("{}: no note", ticket.id),
    }
    Ok(ticket.id)
}

fn main() {
    let mut waiting = vec![
        Ticket { id: 1, note: Some(String::from("printer")) },
        Ticket { id: 2, note: None },
        Ticket { id: 3, note: None },
    ];
    let mut again = Vec::new();
    while let Some(ticket) = waiting.pop() {
        match handle(ticket) {
            Ok(id) => println!("done {id}"),
            Err(mut back) => {
                back.id += 1;
                again.push(back);
            }
        }
    }
    waiting.append(&mut again);
    println!("{} left", waiting.len());
}
