#[derive(Debug)]
enum Ticket {
    New(String),
    Closed,
}
impl Ticket {
    fn close(&mut self) {
        if let Ticket::New(text) = self {
            text.push('!');
            println!("closing {text}");
            *self = Ticket::Closed;
        }
    }
}
fn main() {
    let mut ticket = Ticket::New(String::from("bug"));
    ticket.close();
    println!("{ticket:?}");
}
