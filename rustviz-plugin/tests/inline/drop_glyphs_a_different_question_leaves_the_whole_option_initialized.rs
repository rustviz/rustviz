fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
