fn main() {
    let words = vec![String::from("one"), String::from("three"), String::from("two")];
    let mut short: Vec<&String> = Vec::new();
    for word in &words {
        if word.is_empty() {
            continue;
        } else if word.len() < 4 {
            short.push(word);
        } else {
            println!("long: {word}");
        }
    }
    println!("{short:?} of {}", words.len());
}
