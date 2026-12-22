fn main() {
    let text = String::from("b a c");
    let mut words: Vec<&str> = text.split(' ').collect();
    words.sort();
    let first = words[0];
    words.push("d");
    println!("{first} of {}", words.len());
    let owned: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    drop(text);
    println!("{:?}", owned);
}
