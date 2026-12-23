#[derive(Debug)]
enum Command {
    Add(i32),
    Clear,
}

fn parse(line: &str) -> Result<Command, String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    match parts.as_slice() {
        ["add", number] => {
            let value: i32 = number
                .parse()
                .map_err(|_| format!("bad number: {}", number))?;
            Ok(Command::Add(value))
        }
        ["clear"] => Ok(Command::Clear),
        _ => Err(format!("unknown command: {}", line)),
    }
}

fn main() {
    for line in ["add 5", "add x", "clear", "jump"] {
        match parse(line) {
            Ok(command) => println!("{:?}", command),
            Err(message) => println!("{}", message),
        }
    }
}
