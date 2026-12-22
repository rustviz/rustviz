fn long_words(words: &[String]) -> impl Iterator<Item = &String> {
    words.iter().filter(|word| word.len() > 3)
}

fn main() {
    let words = vec![String::from("tree"), String::from("oak")];
    let mut count = 0;
    for word in long_words(&words) {
        if word == "tree" {
            println!("found {word}");
        }
        count += 1;
    }
    drop(words);
    println!("{count}");
}
