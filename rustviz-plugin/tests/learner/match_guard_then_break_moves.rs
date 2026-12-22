fn main() {
    let password = String::from("open");
    let attempts = [Some("shut"), None, Some("open")];
    let mut tries = 0;
    let opened = loop {
        match attempts[tries] {
            Some(text) if text == password => break password,
            Some(text) => println!("wrong: {text}"),
            None => println!("silence"),
        }
        tries += 1;
        if tries == attempts.len() {
            break String::from("locked out");
        }
    };
    println!("{opened} after {tries}");
}
