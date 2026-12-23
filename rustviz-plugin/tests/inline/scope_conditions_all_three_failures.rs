fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? && b? {
        Some(1)
    } else {
        None
    }
}
