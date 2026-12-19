fn check(a: &str, v: Option<String>) -> usize {
    if a.is_empty() && v.is_some() {
        return a.len() + 1;
    }
    a.len()
}
fn main() {}
