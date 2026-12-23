fn longest<'a>(text: &'a str) -> Option<&'a str> {
    let mut best: Option<&str> = None;
    for line in text.lines() {
        match best {
            Some(b) if b.len() >= line.len() => {}
            _ => best = Some(line),
        }
    }
    best
}

fn main() {
    let text = String::from("one\nthree\nfive");
    let found = longest(&text);
    if let Some(line) = found {
        println!("{}", line);
    }
    let owned = found.map(|s| s.to_uppercase()).unwrap_or_default();
    drop(text);
    println!("{}", owned);
}
