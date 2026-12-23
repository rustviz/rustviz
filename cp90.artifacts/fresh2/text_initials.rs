struct Person {
    first: String,
    last: String,
}

impl Person {
    fn from_line(line: &str) -> Result<Person, String> {
        let mut parts = line.split_whitespace();
        let first = parts.next().ok_or("missing first name")?;
        let last = parts.next().ok_or("missing last name")?;
        Ok(Person { first: first.to_string(), last: last.to_string() })
    }

    fn initials(&self) -> String {
        let mut letters = String::new();
        letters.extend(self.first.chars().next());
        letters.extend(self.last.chars().next());
        letters
    }
}

fn main() {
    let line = String::from("Ada Lovelace");
    match Person::from_line(&line) {
        Ok(person) => println!("{} becomes {}", line, person.initials()),
        Err(problem) => println!("Bad line: {}", problem),
    }
}
