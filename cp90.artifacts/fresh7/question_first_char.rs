fn first_upper(text: &str) -> Option<char> {
    let first = text.chars().next()?;
    Some(first.to_ascii_uppercase())
}

fn main() {
    let words = ["apple", "", "pear"];
    for word in words {
        match first_upper(word) {
            Some(letter) => println!("{} starts with {}", word, letter),
            None => println!("Empty word"),
        }
    }
}
