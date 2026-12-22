fn first_word(s: &str) -> &str {
    let bytes = s.as_bytes();
    for (i, &item) in bytes.iter().enumerate() {
        if item == b' ' {
            return &s[..i];
        }
    }
    s
}

fn main() {
    let mut sentence = String::from("hello wide world");
    let word = first_word(&sentence);
    println!("first word: {word}");
    sentence.clear();
    println!("now empty: {}", sentence.is_empty());
}
