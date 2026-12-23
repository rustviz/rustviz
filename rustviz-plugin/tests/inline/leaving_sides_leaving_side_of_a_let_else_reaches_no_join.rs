fn main() {
    let words = vec!["bee", ""];
    let mut firsts = String::new();
    for word in &words {
        let Some(first) = word.chars().next() else {
            continue;
        };
        firsts.push(first);
        firsts.push_str(word);
    }
    println!("{firsts}");
}
