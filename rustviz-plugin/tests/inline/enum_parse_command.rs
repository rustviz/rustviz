#[derive(Debug)]
enum Command {
    Add(String),
    Remove(usize),
    List,
}

fn parse(input: &str) -> Result<Command, String> {
    let mut words = input.split_whitespace();
    match words.next() {
        Some("add") => {
            let name = words.next().ok_or("add needs a name")?;
            Ok(Command::Add(name.to_string()))
        }
        Some("remove") => {
            let number = words.next().ok_or("remove needs a number")?;
            let index = number.parse().map_err(|_| format!("bad number: {}", number))?;
            Ok(Command::Remove(index))
        }
        Some("list") => Ok(Command::List),
        Some(other) => Err(format!("unknown command: {}", other)),
        None => Err(String::from("empty command")),
    }
}

fn main() {
    let inputs = ["add milk", "remove two", "list"];
    for input in inputs {
        match parse(input) {
            Ok(command) => println!("{:?}", command),
            Err(message) => println!("Error: {}", message),
        }
    }
}
