struct Ticket {
    id: u32,
}
impl Drop for Ticket {
    fn drop(&mut self) {
        println!("ticket {} torn", self.id);
    }
}
struct Desk {
    open: Vec<Ticket>,
    pinned: Ticket,
}
fn main() {
    let mut desk = Desk { open: Vec::new(), pinned: Ticket { id: 0 } };
    for id in 1..4 {
        let ticket = Ticket { id };
        if id == 2 {
            desk.pinned = ticket;
        } else {
            desk.open.push(ticket);
        }
    }
    let first = desk.open.remove(0);
    desk.open.clear();
    println!("kept {} and {}", first.id, desk.pinned.id);
}
