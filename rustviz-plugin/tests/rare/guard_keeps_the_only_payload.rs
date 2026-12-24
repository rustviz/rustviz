// A rejected match guard leaves the entire value for the owner.
// A successful one moves the only String to s.
pub fn size(o: Option<String>) -> usize {
    match o {
        Some(s) if s.is_empty() => s.len(),
        _ => 0,
    }
}
fn main() {}
