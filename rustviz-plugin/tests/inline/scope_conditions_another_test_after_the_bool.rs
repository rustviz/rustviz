fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c && s.len() > 1 {
        Some(1)
    } else {
        None
    }
}
