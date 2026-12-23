fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        drop(s);
        Some(0)
    } else {
        None
    }
}
