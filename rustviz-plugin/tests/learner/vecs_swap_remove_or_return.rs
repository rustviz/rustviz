fn pick(mut cards: Vec<String>, wanted: usize) -> Option<String> {
    if wanted >= cards.len() {
        return None;
    }
    let card = cards.swap_remove(wanted);
    println!("{} left", cards.len());
    Some(card)
}

fn main() {
    let cards = vec![String::from("ace"), String::from("ten")];
    println!("{:?}", pick(cards, 1));
}
