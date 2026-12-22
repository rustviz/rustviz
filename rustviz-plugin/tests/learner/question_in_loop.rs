fn check(word: String) -> Result<String, String> {
    if word.len() > 4 { Err(word) } else { Ok(word) }
}
fn collect(words: Vec<String>) -> Result<Vec<String>, String> {
    let mut kept = Vec::new();
    for w in words {
        let good = check(w)?;
        kept.push(good);
    }
    Ok(kept)
}
fn main() {
    let words = vec![String::from("one"), String::from("three")];
    match collect(words) {
        Ok(list) => println!("{list:?}"),
        Err(bad) => println!("too long: {bad}"),
    }
}
