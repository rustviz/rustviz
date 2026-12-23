fn first_two(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split(',');
    let x = parts.next()?;
    let y = parts.next()?;
    Some((x, y))
}
