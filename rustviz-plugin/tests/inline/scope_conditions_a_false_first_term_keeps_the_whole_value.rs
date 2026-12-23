fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? {
        drop(s);
        Some(1)
    } else {
        None
    }
}
