fn capitalize(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        None => String::new(),
        Some(first) => {
            let mut out = first.to_uppercase().collect::<String>();
            out.push_str(letters.as_str());
            out
        }
    }
}

fn main() {
    let words = vec!["hello", "rust"];
    let mut title = String::new();
    for word in &words {
        title.push_str(&capitalize(word));
        title.push(' ');
    }
    println!("{}{}", title, words.len());
}
