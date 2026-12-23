fn f(word: String) {
    let mut long = Vec::new();
    'keep: {
        match word.len() {
            0 => break 'keep,
            1 => println!("one"),
            _ => {}
        }
        long.push(word);
    }
    println!("{long:?}");
}
