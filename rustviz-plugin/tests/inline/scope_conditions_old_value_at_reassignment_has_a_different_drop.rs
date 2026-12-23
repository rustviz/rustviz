fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(mut s) = a && b? {
        s = String::from("replacement");
        Some(1)
    } else {
        None
    }
}
