enum Command {
    Add(String),
    Remove(usize),
    List,
}

fn execute(command: Command, tasks: &mut Vec<String>) {
    match command {
        Command::Add(task) => tasks.push(task),
        Command::Remove(index) => {
            if index < tasks.len() {
                let removed = tasks.remove(index);
                println!("removed {}", removed);
            } else {
                println!("no task {}", index);
            }
        }
        Command::List => {
            for task in tasks.iter() {
                println!("- {}", task);
            }
        }
    }
}

fn main() {
    let mut tasks = Vec::new();
    execute(Command::Add(String::from("buy milk")), &mut tasks);
    execute(Command::Add(String::from("call mum")), &mut tasks);
    execute(Command::Remove(0), &mut tasks);
    execute(Command::List, &mut tasks);
    println!("{} task(s)", tasks.len());
}
