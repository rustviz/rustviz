fn count_vowels(text: &str) -> usize {
    let mut count = 0;
    for c in text.chars() {
        match c {
            'a' | 'e' | 'i' | 'o' | 'u' => count += 1,
            _ => {}
        }
    }
    count
}

fn main() {
    let mut message = String::from("hello");
    let before = count_vowels(&message);
    message.push_str(", nice to meet you");
    let after = count_vowels(&message);
    println!("{} vowels at first, {} vowels now", before, after);
    println!("The message is: {}", message);
}
