enum Action {
    Add(String),
    Finish(usize),
    Remove(usize),
}

fn apply(tasks: &mut Vec<(String, bool)>, action: Action) {
    match action {
        Action::Add(title) => tasks.push((title, false)),
        Action::Finish(i) if i < tasks.len() => tasks[i].1 = true,
        Action::Remove(i) if i < tasks.len() => {
            let (title, _) = tasks.remove(i);
            println!("Deleted {}", title);
        }
        _ => println!("There is no such task"),
    }
}

fn main() {
    let mut tasks = Vec::new();
    let actions = vec![
        Action::Add("Pay rent".to_string()),
        Action::Add("Book train".to_string()),
        Action::Finish(0),
        Action::Remove(1),
    ];
    for action in actions {
        apply(&mut tasks, action);
    }
    println!("{:?}", tasks);
}
