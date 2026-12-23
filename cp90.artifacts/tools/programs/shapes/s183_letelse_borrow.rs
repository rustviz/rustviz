fn first_word(mut line: String) -> String {
    let Some(word) = line.split(' ').next() else {
        line.push_str("(empty)");
        return line;
    };
    println!("first word: {word}");
    let size = word.len();
    line.truncate(size);
    line
}
