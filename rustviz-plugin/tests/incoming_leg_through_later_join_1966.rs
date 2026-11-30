pub fn conditional_drop(moves: bool, again: bool, item: String, other: String) {
    match moves {
        true => drop(item),
        false => {}
    }
    let length = other.len();
    match again {
        true => { std::hint::black_box(length); }
        false => { std::hint::black_box(0); }
    }
}
