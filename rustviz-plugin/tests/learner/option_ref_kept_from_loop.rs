fn main() {
    let words = vec![String::from("a"), String::from("b")];
    let mut found = None;
    for word in &words {
        if word == "b" {
            found = Some(word);
            break;
        }
    }
    if let Some(word) = found {
        println!("{word}");
    }
    drop(words);
}
