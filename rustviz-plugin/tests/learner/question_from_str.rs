use std::str::FromStr;
struct Pair {
    key: String,
    value: String,
}
impl FromStr for Pair {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (key, value) = s.split_once('=').ok_or(format!("no = in {s}"))?;
        if key.is_empty() {
            return Err(String::from("empty key"));
        }
        Ok(Pair { key: key.to_string(), value: value.to_string() })
    }
}
fn main() -> Result<(), String> {
    let line = String::from("color=blue");
    let pair: Pair = line.parse()?;
    drop(line);
    println!("{} is {}", pair.key, pair.value);
    let other = Pair::from_str("oops");
    if let Err(message) = other {
        println!("{message}");
    }
    Ok(())
}
