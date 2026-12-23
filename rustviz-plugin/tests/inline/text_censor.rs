fn censor(text: &str, banned: &[&str]) -> String {
    let mut result = String::new();
    for word in text.split(' ') {
        if banned.contains(&word) {
            result.push_str(&"*".repeat(word.len()));
        } else {
            result.push_str(word);
        }
        result.push(' ');
    }
    result.trim_end().to_string()
}

fn main() {
    let banned = ["darn", "heck"];
    let comment = String::from("what the heck is this");
    let clean = censor(&comment, &banned);
    println!("Before: {}", comment);
    println!("After: {}", clean);
}
