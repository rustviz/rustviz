fn longest_word(text: &str) -> &str {
    let mut longest = "";
    for word in text.split_whitespace() {
        if word.len() > longest.len() {
            longest = word;
        }
    }
    longest
}

fn main() {
    let sentence = String::from("the quick brown fox jumped over the fence");
    let word = longest_word(&sentence);
    println!("Longest word: {}", word);

    let shout = sentence.to_uppercase();
    println!("{}", shout);
}
