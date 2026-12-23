fn reverse_words(text: &str) -> String {
    let mut reversed = String::new();
    for word in text.split_whitespace().rev() {
        if !reversed.is_empty() {
            reversed.push(' ');
        }
        reversed.push_str(word);
    }
    reversed
}

fn main() {
    let text = "rust is fun";
    let reversed = reverse_words(text);
    println!("{} -> {}", text, reversed);

    let letters: String = text.chars().rev().collect();
    println!("{}", letters);
}
