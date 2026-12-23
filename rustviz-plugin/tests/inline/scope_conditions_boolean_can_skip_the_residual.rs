fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? {
        Some(s)
    } else {
        None
    }
}
