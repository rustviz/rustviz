fn check(word: String) -> Result<String, String> {
    if word.contains(' ') {
        Err(word)
    } else {
        Ok(word)
    }
}

fn main() {
    let words = vec![String::from("apple"), String::from("two words")];
    let mut good = Vec::new();
    let mut bad = Vec::new();

    for word in words {
        match check(word) {
            Ok(word) => good.push(word),
            Err(word) => bad.push(word),
        }
    }

    println!("Good: {:?}", good);
    println!("Bad: {:?}", bad);
}
