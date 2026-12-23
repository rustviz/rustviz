#[derive(Debug)]
enum Command {
    Say(String),
    Move(i32),
    Quit,
}

fn parse_command(input: &str) -> Option<Command> {
    let mut parts = input.split_whitespace();
    let name = parts.next()?;
    match name {
        "say" => {
            let rest: Vec<&str> = parts.collect();
            Some(Command::Say(rest.join(" ")))
        }
        "move" => {
            let steps = parts.next()?.parse().ok()?;
            Some(Command::Move(steps))
        }
        "quit" => Some(Command::Quit),
        _ => None,
    }
}

fn main() {
    let inputs = vec!["say hello there", "move 3", "jump", "quit"];
    for input in &inputs {
        match parse_command(input) {
            Some(Command::Quit) => break,
            Some(command) => println!("{:?}", command),
            None => println!("Unknown command: {}", input),
        }
    }
}
