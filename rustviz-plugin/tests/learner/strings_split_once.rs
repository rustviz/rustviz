fn parse_pair(line: &str) -> Option<(&str, i32)> {
    let (key, value) = line.split_once('=')?;
    let number = value.trim().parse().ok()?;
    Some((key.trim(), number))
}

fn main() {
    let line = String::from("width = 40");
    let pair = parse_pair(&line);
    if let Some((key, number)) = pair {
        println!("{key}: {number}");
    }
    let shout = line.to_uppercase();
    drop(line);
    println!("{shout}");
}
