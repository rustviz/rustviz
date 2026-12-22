trait Greeter {
    fn greet(self) -> String;
}

struct Person {
    name: String,
}

impl Greeter for Person {
    fn greet(self) -> String {
        let mut line = self.name;
        line.insert_str(0, "Hi ");
        line
    }
}

fn welcome(guest: impl Greeter, loud: bool) -> String {
    let line = guest.greet();
    if loud { line.to_uppercase() } else { line }
}

fn main() {
    let guest = Person { name: String::from("Mo") };
    println!("{}", welcome(guest, false));
}
