fn greet(first: Option<String>, last: Option<String>) -> String {
    if let Some(a) = first
        && let Some(b) = last
    {
        return format!("{a} {b}");
    }
    String::from("guest")
}
