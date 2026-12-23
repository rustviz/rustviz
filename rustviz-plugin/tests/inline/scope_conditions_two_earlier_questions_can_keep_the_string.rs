fn test(a: Option<String>, b: Option<bool>, c: Option<bool>, d: Option<u32>) -> Option<usize> {
    let _ = c?;
    let _ = d?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
