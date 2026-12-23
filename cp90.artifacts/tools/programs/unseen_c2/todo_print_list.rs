struct Task {
    title: String,
    done: bool,
}

impl Task {
    fn line(&self) -> String {
        let mark = if self.done { "x" } else { " " };
        format!("[{}] {}", mark, self.title)
    }
}

fn print_all(tasks: &[Task]) {
    if tasks.is_empty() {
        println!("Nothing to do");
        return;
    }
    for task in tasks {
        println!("{}", task.line());
    }
}

fn main() {
    let title = String::from("Practice piano");
    let mut tasks = vec![Task { title, done: false }];
    print_all(&tasks);
    tasks[0].done = true;
    print_all(&tasks);
    tasks.clear();
    print_all(&tasks);
}
