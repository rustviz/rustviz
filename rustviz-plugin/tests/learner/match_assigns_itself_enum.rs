enum Hand {
    Empty,
    Holding(String),
}
fn main() {
    let mut hand = Hand::Empty;
    hand = match hand {
        Hand::Empty => Hand::Holding(String::from("key")),
        Hand::Holding(old) => {
            println!("dropping {old}");
            Hand::Empty
        }
    };
    if let Hand::Holding(item) = hand {
        println!("{item}");
    }
}
