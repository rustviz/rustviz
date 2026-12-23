fn longest(words: Vec<String>) -> usize {
    let mut rest = words.iter();
    let mut best = "";
    while let Some(word) = rest.next() {
        if word.len() > best.len() {
            best = word;
        }
    }
    println!("longest: {best}");
    let size = best.len();
    drop(words);
    size
}
