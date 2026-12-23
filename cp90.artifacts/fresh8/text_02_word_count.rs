use std::collections::HashMap;

fn count_words(text: &str) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        let word = word.to_lowercase();
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let text = "The dog saw the other dog";
    let counts = count_words(text);

    let mut words: Vec<&String> = counts.keys().collect();
    words.sort();
    for word in words {
        println!("{}: {}", word, counts[word]);
    }
}
