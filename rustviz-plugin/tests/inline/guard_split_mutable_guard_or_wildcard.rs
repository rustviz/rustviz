fn check(mut slot: Option<String>, other: &mut String) -> usize {
    match slot {
        Some(ref mut s) if !s.is_empty() && !other.is_empty() => {
            s.push_str(other);
            s.len()
        }
        _ => {
            other.push('!');
            0
        }
    }
}
