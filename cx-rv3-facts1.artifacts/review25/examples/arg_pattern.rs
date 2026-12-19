fn count(ref s: String) -> usize {
    s.len()
}
fn write(ref mut s: String) {
    s.push('k');
}
