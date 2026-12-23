enum Command {
    Get(String),
    Set(String, String),
}

fn parse(line: &str) -> Option<Command> {
    let mut words = line.split(' ');
    let action = words.next()?;
    let key = words.next()?.to_string();
    match action {
        "get" => Some(Command::Get(key)),
        "set" => {
            let value = words.next()?;
            Some(Command::Set(key, value.to_string()))
        }
        _ => None,
    }
}

fn main() {
    let input = String::from("set color blue");
    match parse(&input) {
        Some(Command::Get(key)) => println!("get {}", key),
        Some(Command::Set(key, value)) => println!("set {} to {}", key, value),
        None => println!("could not parse '{}'", input),
    }
}
