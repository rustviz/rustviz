struct Person {
    first: String,
    middle: Option<String>,
    last: String,
}

impl Person {
    fn full_name(&self) -> String {
        let mut name = self.first.clone();
        if let Some(middle) = &self.middle {
            name.push(' ');
            name.push_str(middle);
        }
        name.push(' ');
        name.push_str(&self.last);
        name
    }
}

fn main() {
    let mut person = Person {
        first: String::from("Mary"),
        middle: None,
        last: String::from("Shelley"),
    };
    println!("{}", person.full_name());

    person.middle = Some(String::from("Wollstonecraft"));
    println!("{}", person.full_name());
}
