fn f(words: Vec<String>, n: usize) {
    let mut long = Vec::new();
    for word in words {
        'keep: {
            match word.len() {
                0 => break 'keep,
                1 => println!("one"),
                _ => {}
            }
            if n == 2 {
                break 'keep;
            }
            long.push(word);
        }
        println!("next");
    }
    println!("{long:?}");
}
