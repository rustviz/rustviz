enum Command {
    Say(String),
    Wait,
    Quit,
}

fn main() {
    let script = vec![
        Command::Say(String::from("hello")),
        Command::Wait,
        Command::Say(String::from("goodbye")),
        Command::Quit,
    ];
    let mut spoken = String::new();

    for command in script {
        let text = match command {
            Command::Say(text) => text,
            Command::Wait => continue,
            Command::Quit => break,
        };
        spoken.push_str(&text);
        spoken.push('.');
    }

    println!("Said: {}", spoken);
}
