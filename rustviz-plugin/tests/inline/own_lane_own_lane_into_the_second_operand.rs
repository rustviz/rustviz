fn ensure_nonempty(s: &mut String) -> bool {
    let r: &str = s.as_str();
    !r.is_empty() || {
        s.push_str("default");
        true
    }
}
