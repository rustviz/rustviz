fn parse_setting(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn main() {
    let config = String::from("# colors\nbackground = black\ntext = white\n");
    let mut found = 0;

    for line in config.lines() {
        if let Some((key, value)) = parse_setting(line) {
            println!("{} is set to {}", key, value);
            found += 1;
        }
    }

    println!("Found {} settings", found);
}
