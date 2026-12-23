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
    let title = "a tale of two cities";
    let mut output = String::new();
    for word in title.split(' ') {
        if !output.is_empty() {
            output.push(' ');
        }
        let capitalized = capitalize(word);
        output.push_str(&capitalized);
    }
    println!("{}", output);
}
