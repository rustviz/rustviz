fn join_short(words: Vec<String>) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in words {
        if line.len() + word.len() < 20 {
            line.push_str(&word);
        } else {
            lines.push(line);
            line = word;
        }
    }
    lines.push(line);
    lines
}
