fn shorten(mut text: String, max: usize) -> String {
    if text.len() <= max {
        text.push('.');
        return text;
    }
    text.truncate(max);
    text.push_str("...");
    println!("{text}");
    text
}
