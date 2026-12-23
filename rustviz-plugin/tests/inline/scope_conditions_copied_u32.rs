fn test(a: Option<u32>, b: Option<bool>, c: bool) -> Option<u32> {
    if let Some(s) = a && b? && c {
        Some(s)
    } else {
        None
    }
}
