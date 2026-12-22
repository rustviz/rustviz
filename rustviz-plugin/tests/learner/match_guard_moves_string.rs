fn main() {
    let input = Some(String::from("save"));
    let limit = 3;
    let command = match input {
        Some(word) if word.len() > limit => word,
        Some(word) => {
            println!("short: {word}");
            String::from("help")
        }
        None => String::from("quit"),
    };
    println!("{command}");
}
