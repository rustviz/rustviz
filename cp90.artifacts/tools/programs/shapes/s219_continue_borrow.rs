fn double_long(words: &mut Vec<String>) {
    for index in 0..words.len() {
        let word = &words[index];
        if word.len() < 4 {
            println!("skipping {word}");
            continue;
        }
        let twice = word.repeat(2);
        words[index] = twice;
    }
    println!("{words:?}");
}
