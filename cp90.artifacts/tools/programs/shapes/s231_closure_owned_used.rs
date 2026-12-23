fn print_with(prefix: String, words: &[&str], loud: bool) {
    let show = |word: &str| {
        if loud {
            println!("{prefix}: {word}!");
        } else {
            println!("{prefix}: {word}");
        }
    };
    for word in words {
        show(word);
    }
    println!("prefix was {prefix}");
}
