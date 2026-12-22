fn first_digit(text: &str) -> Option<usize> {
    for (i, c) in text.char_indices() {
        if c.is_ascii_digit() {
            return Some(i);
        }
    }
    None
}

fn main() {
    let room = String::from("B12");
    let at = first_digit(&room);
    println!("{room} {at:?}");
}
