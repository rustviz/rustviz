fn read(line: &str) -> Result<String, String> {
    if line.is_empty() {
        return Err(String::from("empty"));
    }
    Ok(line.to_string())
}
fn join(a: &str, b: &str) -> Result<String, String> {
    let mut out = read(a)?;
    let tail = read(b)?;
    out.push_str(&tail);
    Ok(out)
}
fn main() {
    let r = join("ab", "");
    println!("{r:?}");
}
