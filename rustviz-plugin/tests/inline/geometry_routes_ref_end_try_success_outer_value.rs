fn test(a: Option<String>, b: Option<bool>, s: String) -> Option<usize> {
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        Some(s.len())
    }
}
