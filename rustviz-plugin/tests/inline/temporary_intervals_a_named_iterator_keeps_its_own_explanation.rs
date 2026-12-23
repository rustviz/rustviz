fn detached(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let first = chars.next();
    let second = s.chars().next();
    first.or(second)
}
