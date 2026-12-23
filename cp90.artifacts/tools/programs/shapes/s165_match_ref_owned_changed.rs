fn describe(size: &Option<u32>) -> String {
    let mut text = String::from("size: ");
    match size {
        Some(number) => text.push_str(&number.to_string()),
        None => text.push_str("unknown"),
    }
    text.push('.');
    println!("{text}");
    text
}
