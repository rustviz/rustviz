fn repeat(word: String, times: u32) -> usize {
    let mut round = 0;
    loop {
        if round == times {
            break;
        }
        println!("{round}: {word}");
        round += 1;
    }
    println!("done with {word}");
    word.len()
}
