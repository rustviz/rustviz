fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c && s > 1 {
        Some(s)
    } else {
        None
    }
}
