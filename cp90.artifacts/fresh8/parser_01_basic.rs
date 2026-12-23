enum Command {
    Say(String),
    Quit,
    Unknown,
}

fn parse(line: &str) -> Command {
    if line == "quit" {
        Command::Quit
    } else if let Some(rest) = line.strip_prefix("say ") {
        Command::Say(rest.to_string())
    } else {
        Command::Unknown
    }
}

fn main() {
    let lines = vec!["say hello", "dance", "quit", "say again"];
    for line in lines {
        let command = parse(line);
        match command {
            Command::Say(text) => println!("{}", text),
            Command::Unknown => println!("I don't know '{}'", line),
            Command::Quit => break,
        }
    }
    println!("bye");
}
