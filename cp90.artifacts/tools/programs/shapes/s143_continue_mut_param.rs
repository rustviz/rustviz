fn count_words(words: &[&str], total: &mut u32) {
    for word in words {
        if word.is_empty() {
            continue;
        }
        *total += 1;
        println!("{word}");
    }
    println!("{total} words");
}
