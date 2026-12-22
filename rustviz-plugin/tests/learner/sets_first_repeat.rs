use std::collections::HashSet;

fn main() {
    let words = vec!["a", "b", "a", "c"];
    let mut seen = HashSet::new();
    let mut repeated = None;
    for word in &words {
        if !seen.insert(*word) {
            repeated = Some(word);
            break;
        }
    }
    println!("{}", seen.len());
    match repeated {
        Some(word) => println!("{word} again"),
        None => println!("no repeats"),
    }
    drop(words);
}
