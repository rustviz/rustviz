fn read_value(o: Option<String>, stop: bool) -> Option<usize> {
    let token = o?;
    if stop {
        return Some(token.len());
    }
    Some(0)
}
