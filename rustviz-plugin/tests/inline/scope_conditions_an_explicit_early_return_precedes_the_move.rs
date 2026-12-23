fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if c.is_none() { return None; }
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
