fn step(s: String, go: bool) -> Result<String, String> {
    let t = if go { Ok(s) } else { Err(s) };
    let u = t?;
    Ok(u)
}
fn main() { let _ = step(String::new(), true); }
