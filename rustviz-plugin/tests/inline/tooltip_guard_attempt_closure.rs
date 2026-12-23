fn check_match(opt: Option<String>) -> String {
    match opt {
        Some(s) if (|| s.starts_with('a'))() => s,
        Some(s) => s,
        None => String::new(),
    }
}
