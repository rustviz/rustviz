fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && c? {
        Some(1)
    } else {
        None
    }
}
