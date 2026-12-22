fn main() {
    let words = vec![String::from("a")];
    let mut found = &words[0];
    for word in &words {
        found = word;
    }
    println!("{found}");
    drop(words);
}
