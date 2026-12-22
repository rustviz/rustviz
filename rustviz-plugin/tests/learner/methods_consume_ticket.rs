struct Ticket {
    title: String,
    open: bool,
}
impl Ticket {
    fn is_open(&self) -> bool {
        self.open
    }
    fn close(self) -> String {
        println!("closing {}", self.title);
        self.title
    }
}
fn main() {
    let ticket = Ticket { title: String::from("Fix bug"), open: true };
    if ticket.is_open() {
        let title = ticket.close();
        println!("closed {title}");
    } else {
        println!("already closed: {}", ticket.title);
    }
}
