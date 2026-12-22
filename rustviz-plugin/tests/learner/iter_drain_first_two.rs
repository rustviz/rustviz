fn main() {
    let mut deck = vec![1, 2, 3, 4];
    if deck.len() < 2 {
        return;
    }
    for card in deck.drain(..2) {
        println!("play {card}");
    }
    deck.push(9);
    println!("{deck:?}");
}
