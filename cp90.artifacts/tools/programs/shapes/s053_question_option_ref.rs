fn initials(full_name: &str) -> Option<String> {
    let mut letters = String::new();
    let mut parts = full_name.split(' ');
    let first = parts.next()?;
    letters.push(first.chars().next()?);
    let last = parts.next()?;
    letters.push(last.chars().next()?);
    Some(letters)
}
