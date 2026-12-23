fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = b?;
    let b = c;
    if let Some(s) = a && b? {
        Some(1)
    } else {
        None
    }
}
