fn first_repeat(words: Vec<String>) -> Option<String> {
    let mut previous = String::new();
    for word in words {
        if word == previous {
            return Some(previous);
        }
        previous = word;
    }
    println!("ends with {previous}");
    None
}
