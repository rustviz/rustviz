fn sort_letters(letters: Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    for letter in letters {
        if letter.contains("advert") {
            drop(letter);
            println!("thrown away");
            continue;
        }
        kept.push(letter);
    }
    kept
}
