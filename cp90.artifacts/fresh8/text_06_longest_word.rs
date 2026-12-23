fn longest_word(text: &str) -> Option<&str> {
    let mut longest: Option<&str> = None;
    for word in text.split(' ') {
        match longest {
            Some(current) if current.len() >= word.len() => {}
            _ => longest = Some(word),
        }
    }
    longest
}

fn main() {
    let mut text = String::from("we like programming");
    if let Some(word) = longest_word(&text) {
        println!("longest word: {}", word);
    }

    text.push_str(" and crosswordpuzzles");
    let word = longest_word(&text).unwrap_or("nothing");
    println!("longest word now: {}", word);
}
