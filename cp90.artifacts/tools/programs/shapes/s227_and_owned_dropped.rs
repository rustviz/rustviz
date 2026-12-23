fn enter(ticket: String, age: u32, vip: bool) -> bool {
    if age < 18 || ticket.is_empty() {
        drop(ticket);
        println!("no entry");
        return false;
    }
    if vip && ticket.len() > 3 {
        println!("{ticket}: front row");
    }
    true
}
