fn hand_out(mut cards: Vec<String>, goal: String) -> Option<String> {
    loop {
        let card = cards.pop()?;
        if card == goal {
            println!("{} cards left", cards.len());
            return Some(goal);
        }
        println!("not {card}");
    }
}
