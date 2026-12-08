fn consume(left: String, right: String) -> usize {
    left.len() + right.len()
}

fn copied(pair: (usize, usize)) -> usize {
    pair.0 + pair.1
}

fn main() {
    let pair = (String::from("a"), String::from("bb"));
    assert_eq!(consume(pair.0, pair.1), 3);
    assert_eq!(copied((4, 5)), 9);
}
