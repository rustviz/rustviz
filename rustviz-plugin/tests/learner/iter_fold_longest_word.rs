fn longest<'a>(words: &[&'a str]) -> &'a str {
    words.iter().fold("", |best, word| {
        if word.len() > best.len() { word } else { best }
    })
}

fn main() {
    let text = String::from("one three five");
    let words: Vec<&str> = text.split(' ').collect();
    let top = longest(&words);
    drop(words);
    println!("{top}");
    let joined = text.chars().fold(String::new(), |mut out, c| {
        out.insert(0, c);
        out
    });
    println!("{joined}");
}
