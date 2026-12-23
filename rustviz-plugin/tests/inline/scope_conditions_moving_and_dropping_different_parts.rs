fn test(a: Option<(String,String)>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? && c? {
        Some(s.0)
    } else {
        None
    }
}
