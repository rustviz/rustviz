fn split_pair(entry: &str) -> Option<(String, u32)> {
    let mut parts = entry.split('=');
    let Some(key) = parts.next() else {
        return None;
    };
    let Some(value) = parts.next() else {
        return None;
    };
    let number = value.parse().ok()?;
    Some((key.to_string(), number))
}
