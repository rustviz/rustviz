struct Contact {
    name: String,
    email: Option<String>,
}

impl Contact {
    fn domain(&self) -> Option<&str> {
        let email = self.email.as_ref()?;
        let at = email.find('@')?;
        Some(&email[at + 1..])
    }
}

fn main() {
    let contacts = vec![
        Contact { name: String::from("Ines"), email: Some(String::from("ines@mail.org")) },
        Contact { name: String::from("Karl"), email: None },
    ];

    for contact in &contacts {
        if let Some(domain) = contact.domain() {
            println!("{} uses {}", contact.name, domain);
        } else {
            println!("{} has no usable email", contact.name);
        }
    }
}
