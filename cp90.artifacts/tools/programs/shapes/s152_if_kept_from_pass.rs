fn count_repeats(words: Vec<String>) -> u32 {
    let mut previous = String::new();
    let mut repeats = 0;
    for word in words {
        if word == previous {
            repeats += 1;
        }
        previous = word;
    }
    repeats
}
