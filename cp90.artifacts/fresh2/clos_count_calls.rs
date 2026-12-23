fn main() {
    let words = vec!["apple", "fig", "banana", "kiwi"];
    let mut letters = 0;

    words.iter().for_each(|word| {
        letters += word.len();
    });
    println!("{} letters in total", letters);

    let long_words = words.iter().filter(|word| word.len() > 4).count();
    if long_words > 0 {
        println!("{} long words", long_words);
    }

    let has_fig = words.iter().any(|word| *word == "fig");
    println!("Has a fig: {}", has_fig);
}
