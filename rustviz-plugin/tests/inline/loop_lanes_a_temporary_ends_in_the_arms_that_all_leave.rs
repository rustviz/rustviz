fn next_long(words: &mut Vec<String>) -> Option<String> {
    let result = loop {
        match words.pop() {
            Some(word) if word.len() > 4 => break Some(word),
            Some(_) => continue,
            None => break None,
        }
    };
    println!("{} left", words.len());
    result
}
