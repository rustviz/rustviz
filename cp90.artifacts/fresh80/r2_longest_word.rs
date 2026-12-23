fn main() {
    let words = vec![
        String::from("pear"),
        String::from("pineapple"),
        String::from("fig"),
    ];

    let mut longest = &words[0];
    for word in &words {
        if word.len() > longest.len() {
            longest = word;
        }
    }

    println!("The longest word is {}", longest);
    println!("We looked at {} words", words.len());
}
