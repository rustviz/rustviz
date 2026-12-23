fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        let _ = b?;
        Some(s.len())
    } else {
        None
    }
}
