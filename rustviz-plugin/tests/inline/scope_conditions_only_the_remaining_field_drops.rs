fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s.0)
    } else {
        None
    }
}
