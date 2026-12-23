fn split_setting(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let value = value.trim();
    if key.is_empty() {
        return None;
    }
    Some((key, value))
}

fn main() {
    let line = String::from("color = blue");
    if let Some((key, value)) = split_setting(&line) {
        println!("{} is set to {}", key, value);
    } else {
        println!("Cannot read line: {}", line);
    }

    let broken = "just some words";
    match split_setting(broken) {
        Some((key, _)) => println!("Found key {}", key),
        None => println!("No setting in '{}'", broken),
    }
}
