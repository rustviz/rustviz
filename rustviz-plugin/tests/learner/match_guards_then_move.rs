fn main() {
    let password = Some(String::from("hunter2"));
    let attempts = 2;
    match password {
        Some(word) if word.len() < 8 => println!("{word} is too short"),
        Some(word) if attempts > 3 => println!("locked with {word}"),
        Some(word) => {
            let saved = word;
            println!("saved {saved}");
        }
        None => println!("no password"),
    }
    println!("{attempts} attempts");
}
