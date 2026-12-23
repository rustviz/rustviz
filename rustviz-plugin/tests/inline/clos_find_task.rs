struct Task {
    title: String,
    done: bool,
}

impl Task {
    fn finish(&mut self) {
        self.done = true;
    }
}

fn next_task(tasks: &[Task]) -> Option<&Task> {
    tasks.iter().find(|task| !task.done)
}

fn main() {
    let mut tasks = vec![
        Task { title: String::from("wash dishes"), done: true },
        Task { title: String::from("buy bread"), done: false },
    ];

    if let Some(task) = next_task(&tasks) {
        println!("Next: {}", task.title);
    }

    tasks.iter_mut().for_each(|task| task.finish());
    match next_task(&tasks) {
        Some(task) => println!("Next: {}", task.title),
        None => println!("All done"),
    }
}
