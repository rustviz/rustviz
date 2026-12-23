fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && c? && c? {
        Some(s.len())
    } else {
        None
    }
}
