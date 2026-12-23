fn letter(s: &str) -> Option<u32> {
    let c = s.chars().next()?;
    Some(c as u32)
}
