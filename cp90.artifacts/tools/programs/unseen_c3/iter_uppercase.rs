fn main() {
    let words = vec!["apple", "fig", "banana", "kiwi"];
    let min_length = 4;

    let long_words: Vec<String> = words
        .iter()
        .filter(|word| word.len() >= min_length)
        .map(|word| word.to_uppercase())
        .collect();

    for word in &long_words {
        println!("{}", word);
    }
    println!("{} of {} words are long", long_words.len(), words.len());
}
