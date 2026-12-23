fn test(a: Option<u32>, b: Option<bool>) -> Option<u32> {
    if let Some(s) = a && b? {
        Some(s)
    } else {
        None
    }
}
