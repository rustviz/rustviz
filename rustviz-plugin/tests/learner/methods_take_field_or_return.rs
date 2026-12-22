struct Seat {
    guest: Option<String>,
}

impl Seat {
    fn leave(&mut self) -> String {
        if self.guest.is_none() {
            return String::from("empty");
        }
        let guest = self.guest.take();
        println!("{}", self.guest.is_none());
        guest.unwrap()
    }
}

fn main() {
    let mut seat = Seat { guest: Some(String::from("Ann")) };
    println!("{}", seat.leave());
    println!("{}", seat.leave());
}
