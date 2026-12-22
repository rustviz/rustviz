struct Ticket {
    seat: u32,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        println!("return seat {}", self.seat);
    }
}

fn sell(ticket: Ticket) {
    println!("sold {}", ticket.seat);
}

fn main() {
    for seat in 1..=3 {
        let ticket = Ticket { seat };
        if seat == 2 {
            sell(ticket);
            continue;
        }
        println!("kept {}", ticket.seat);
    }
}
