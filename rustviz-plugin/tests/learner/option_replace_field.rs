struct Seat {
    guest: Option<String>,
}

impl Seat {
    fn sit(&mut self, name: String) -> Option<String> {
        let previous = self.guest.replace(name);
        if previous.is_none() {
            return None;
        }
        previous
    }
}

fn main() {
    let mut seat = Seat { guest: None };
    seat.sit(String::from("Ivy"));
    match seat.sit(String::from("Joe")) {
        Some(name) => println!("{} stood up", name),
        None => println!("was free"),
    }
    let now = seat.guest.as_deref().unwrap_or("nobody");
    println!("{}", now);
}
