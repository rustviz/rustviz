use std::collections::HashMap;

fn main() {
    let text = String::from("red blue red green blue red");
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for word in text.split(' ') {
        *counts.entry(word).or_insert(0) += 1;
    }

    let mut pairs: Vec<(&str, i32)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1));
    for (word, count) in &pairs {
        println!("{}: {}", word, count);
    }

    let total: i32 = pairs.iter().map(|(_, count)| count).sum();
    println!("{} words in total", total);
}
