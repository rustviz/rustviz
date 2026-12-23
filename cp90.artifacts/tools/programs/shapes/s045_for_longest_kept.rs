fn longest(words: &[String]) -> &str {
    let mut best = "";
    for word in words {
        if word.len() > best.len() {
            best = word;
        }
    }
    best
}
