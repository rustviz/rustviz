fn last_line(text: &str) -> Option<&str> {
    let mut last = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        last = Some(trimmed);
    }
    last
}

fn main() {
    let log = String::from("starting\nloading files\n\nfinished\n\n");
    let line = last_line(&log);
    match line {
        Some(line) => println!("The log ends with '{}'", line),
        None => println!("The log is empty"),
    }
    println!("The log has {} bytes", log.len());
}
