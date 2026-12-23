struct Task {
    title: String,
    done: bool,
}

struct TodoList {
    tasks: Vec<Task>,
}

impl TodoList {
    fn add(&mut self, title: &str) {
        let task = Task { title: title.to_string(), done: false };
        self.tasks.push(task);
    }

    fn finish(&mut self, index: usize) {
        if let Some(task) = self.tasks.get_mut(index) {
            task.done = true;
        }
    }

    fn remove(&mut self, index: usize) -> Task {
        self.tasks.remove(index)
    }
}

fn main() {
    let mut list = TodoList { tasks: Vec::new() };
    list.add("Buy milk");
    list.add("Call mom");
    list.finish(0);
    let removed = list.remove(0);
    println!("Removed {} (done: {})", removed.title, removed.done);
    println!("{} tasks left", list.tasks.len());
}
