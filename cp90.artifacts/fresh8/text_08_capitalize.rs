fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => {
            let mut result = first.to_uppercase().to_string();
            result.push_str(chars.as_str());
            result
        }
        None => String::new(),
    }
}

fn main() {
    let title = String::from("a day at the lake");
    let mut words = Vec::new();
    for word in title.split(' ') {
        let capitalized = capitalize(word);
        words.push(capitalized);
    }
    let new_title = words.join(" ");
    println!("{} -> {}", title, new_title);
    println!("{} words", words.len());
}
