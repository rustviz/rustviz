fn shortest(words: &mut Vec<String>) {
    let mut best = &words[0];
    for word in words.iter() {
        if word.len() < best.len() {
            best = word;
        }
    }
    println!("shortest: {best}");
    words.clear();
}
