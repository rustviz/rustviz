fn collect(words: Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    for word in words {
        match word.as_str() {
            "stop" => break,
            "" => continue,
            _ => kept.push(word),
        }
    }
    println!("{} kept", kept.len());
    kept
}
