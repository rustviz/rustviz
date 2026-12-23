fn hide_vowels(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            'a' | 'e' | 'i' | 'o' | 'u' => hidden.push('*'),
            _ => hidden.push(letter),
        }
    }
    hidden
}

fn main() {
    let secret = String::from("meet me at noon");
    let mut message = hide_vowels(&secret);
    message.push('!');
    println!("{} -> {}", secret, message);
}
