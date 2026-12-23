fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        let _ = c?;
        Some(s.len())
    } else {
        None
    }
}
