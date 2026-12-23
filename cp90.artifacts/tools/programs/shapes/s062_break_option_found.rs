fn main() {
    let words = ["tea", "coffee", "juice"];
    let mut found = None;
    for word in words {
        if word.len() > 4 {
            found = Some(word.to_string());
            break;
        }
    }
    match found {
        Some(word) => println!("found {word}"),
        None => println!("nothing"),
    }
}
