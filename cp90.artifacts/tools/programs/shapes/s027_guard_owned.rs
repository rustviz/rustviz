fn label(word: Option<String>) -> String {
    match word {
        Some(text) if text.len() > 3 => text,
        Some(text) => format!("short: {text}"),
        None => String::from("none"),
    }
}
