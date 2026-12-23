fn read(text: &str) -> Result<u32, String> {
    let line = text.lines().next().ok_or_else(|| String::from("empty"))?;
    let number: u32 = line.trim().parse().map_err(|_| format!("bad: {line}"))?;
    Ok(number)
}

fn pair(text: &str) -> Option<(String, u32)> {
    let (key, value) = text.split_once('=')?;
    let value = Some(value).filter(|v| !v.is_empty())?.parse().ok()?;
    Some((key.to_string(), value))
}

fn main() {
    println!("{:?} {:?}", read("12"), pair("a=3"));
}
