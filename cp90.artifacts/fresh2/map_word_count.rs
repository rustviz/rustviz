use std::collections::HashMap;

fn main() {
    let text = String::from("red blue red green blue red");
    let mut counts = HashMap::new();

    for word in text.split_whitespace() {
        let count = counts.entry(word).or_insert(0);
        *count += 1;
    }

    for (word, count) in &counts {
        println!("{}: {}", word, count);
    }
    println!("{} different words", counts.len());
}
