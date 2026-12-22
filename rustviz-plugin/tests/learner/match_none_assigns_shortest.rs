fn main() {
    let words = ["pear", "fig", "apple"];
    let mut shortest: Option<String> = None;
    for word in words {
        match &shortest {
            Some(best) if best.len() <= word.len() => println!("keep {best}"),
            Some(_) => shortest = Some(word.to_string()),
            None => shortest = Some(word.to_string()),
        }
    }
    println!("{shortest:?}");
}
