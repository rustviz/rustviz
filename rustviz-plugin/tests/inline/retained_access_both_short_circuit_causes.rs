fn run(a: bool, b: bool, s: String) -> Option<usize> {
    let Some(item) = s.lines().next() else { return None };
    if a && b {
        drop(&item);
    }
    Some(s.len())
}
