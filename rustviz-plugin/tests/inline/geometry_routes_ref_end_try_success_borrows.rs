fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &a && b? {
        Some(s.len())
    } else {
        None
    }
}
