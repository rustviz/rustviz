fn f(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? && c? {
        Some(s)
    } else {
        None
    }
}
