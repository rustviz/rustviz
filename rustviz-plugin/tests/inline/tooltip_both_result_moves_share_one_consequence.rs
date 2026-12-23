fn step(s: String, go: bool) -> Result<String, String> {
    let t = if go { Ok(s) } else { Err(String::new()) };
    t
}
fn main() { let _ = step(String::new(), true); }
