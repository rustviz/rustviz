#[derive(Debug)]
struct Card {
    suit: char,
    rank: u8,
}
impl PartialEq for Card {
    fn eq(&self, other: &Card) -> bool {
        self.rank == other.rank
    }
}
struct Hand {
    cards: Vec<Card>,
}
impl Hand {
    fn take_match(&mut self, wanted: &Card) -> Option<Card> {
        let at = self.cards.iter().position(|c| c == wanted)?;
        let card = self.cards.remove(at);
        Some(card)
    }
}
fn main() {
    let mut hand = Hand { cards: vec![Card { suit: 'h', rank: 4 }] };
    let wanted = Card { suit: 's', rank: 4 };
    if let Some(card) = hand.take_match(&wanted) {
        println!("{} beats {}", card.suit, wanted.suit);
    }
    println!("{:?}", hand.take_match(&wanted));
}
