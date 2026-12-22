enum Command {
    Add(String),
    Undo,
    Quit,
}

fn parse(line: &str) -> Option<Command> {
    match line.split_once(' ') {
        Some(("add", text)) => Some(Command::Add(text.to_string())),
        None if line == "undo" => Some(Command::Undo),
        None if line == "quit" => Some(Command::Quit),
        _ => None,
    }
}

fn main() {
    let mut notes = Vec::new();
    for line in ["add milk", "add tea", "undo", "jump", "quit", "add salt"] {
        let Some(command) = parse(line) else {
            println!("unknown: {line}");
            continue;
        };
        match command {
            Command::Add(text) => notes.push(text),
            Command::Undo => drop(notes.pop()),
            Command::Quit => break,
        }
    }
    println!("{notes:?}");
}
