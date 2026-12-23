fn average_word_length(text: &str) -> Option<f64> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let mut letters = 0;
    for word in &words {
        letters += word.len();
    }
    Some(letters as f64 / words.len() as f64)
}

fn main() {
    let texts = ["a small test", ""];
    for text in texts.iter() {
        match average_word_length(text) {
            Some(average) => println!("'{}': {:.2}", text, average),
            None => println!("'{}' has no words", text),
        }
    }
}
