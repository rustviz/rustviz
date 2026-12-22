use std::collections::HashMap;

fn main() {
    let words = ["tea", "milk", "tea"];
    let mut lengths = HashMap::new();
    for word in words {
        if lengths.contains_key(word) {
            continue;
        }
        lengths.insert(word, word.len());
    }
    println!("{}", lengths.len());
}
