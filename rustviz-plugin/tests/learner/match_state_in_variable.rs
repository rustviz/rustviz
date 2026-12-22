enum Hand {
    Empty,
    Holding(String),
}
fn main() {
    let mut hand = Hand::Empty;
    for item in ["key", "lamp"] {
        hand = match hand {
            Hand::Empty => Hand::Holding(item.to_string()),
            Hand::Holding(old) => {
                println!("dropping {old}");
                Hand::Empty
            }
        };
    }
    if let Hand::Holding(item) = hand {
        println!("still holding {item}");
    }
}
