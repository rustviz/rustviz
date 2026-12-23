struct Card {
    pin: String,
    attempts: u8,
}

fn check_pin(card: &mut Card, entered: &str) -> Result<(), &'static str> {
    if card.attempts >= 3 {
        return Err("Card is blocked");
    }
    if card.pin != entered {
        card.attempts += 1;
        return Err("Wrong PIN");
    }
    card.attempts = 0;
    Ok(())
}

fn main() {
    let mut card = Card { pin: "4711".to_string(), attempts: 0 };
    let entries = ["0000", "1234", "4711"];
    for entry in entries.iter() {
        let result = check_pin(&mut card, entry);
        if result.is_ok() {
            println!("Welcome!");
            break;
        }
        println!("{} (attempt {})", result.unwrap_err(), card.attempts);
    }
}
