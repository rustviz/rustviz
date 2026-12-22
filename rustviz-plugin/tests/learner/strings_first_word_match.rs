fn first_word(text: &str) -> &str {
    match text.find(' ') {
        Some(end) => &text[..end],
        None => text,
    }
}

fn main() {
    let mut line = String::from("hello big world");
    let word = first_word(&line);
    let size = word.len();
    println!("{word}");
    line.truncate(size);
    line.push('!');
    println!("{line}");
}
