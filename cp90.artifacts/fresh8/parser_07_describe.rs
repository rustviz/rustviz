enum Command {
    Open { file: String },
    Copy { from: String, to: String },
    Exit,
}

impl Command {
    fn describe(&self) -> String {
        match self {
            Command::Open { file } => format!("open {}", file),
            Command::Copy { from, to } => format!("copy {} to {}", from, to),
            Command::Exit => String::from("exit"),
        }
    }
}

fn main() {
    let source = String::from("notes.txt");
    let open = Command::Open {
        file: source.clone(),
    };
    let copy = Command::Copy {
        from: source,
        to: String::from("backup.txt"),
    };
    let commands = [open, copy, Command::Exit];
    for command in commands.iter() {
        println!("{}", command.describe());
    }
}
