fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        if s.0.is_empty() { Some(s.1) } else { Some(s.0) }
    } else {
        None
    }
}
