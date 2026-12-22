fn longest_word(text: &str) -> &str {
    let mut best = "";
    for word in text.split_whitespace() {
        if word.len() <= best.len() {
            continue;
        }
        best = word;
    }
    best
}

fn main() {
    let text = String::from("the quick brown fox");
    let best = longest_word(&text);
    println!("{best}");
    let owned = best.to_string();
    drop(text);
    println!("{owned}");
}
