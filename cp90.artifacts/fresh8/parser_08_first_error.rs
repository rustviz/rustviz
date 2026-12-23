#[derive(Debug)]
enum Command {
    Left,
    Right,
}

fn parse_one(word: &str) -> Result<Command, String> {
    match word {
        "left" => Ok(Command::Left),
        "right" => Ok(Command::Right),
        other => Err(format!("cannot turn '{}'", other)),
    }
}

fn parse_all(text: &str) -> Result<Vec<Command>, String> {
    let mut commands = Vec::new();
    for word in text.split_whitespace() {
        let command = parse_one(word)?;
        commands.push(command);
    }
    Ok(commands)
}

fn main() {
    let text = String::from("left right up");
    let result = parse_all(&text);
    match result {
        Ok(commands) => println!("{} turns: {:?}", commands.len(), commands),
        Err(message) => println!("error in '{}': {}", text, message),
    }
}
