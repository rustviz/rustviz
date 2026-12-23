fn first_word(line: String) -> usize {
    let Some(word) = line.split(' ').next() else {
        println!("empty: {line}");
        return 0;
    };
    println!("{word} from {line}");
    word.len()
}
