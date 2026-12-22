fn last_letters(words: &[String]) -> Result<Vec<char>, String> {
    let mut letters = Vec::new();
    for word in words {
        let letter = word.chars().last().ok_or("empty word")?;
        letters.push(letter);
    }
    Ok(letters)
}

fn main() {
    let words = vec![String::from("sun"), String::new()];
    println!("{:?}", last_letters(&words));
    println!("{}", words.len());
}
