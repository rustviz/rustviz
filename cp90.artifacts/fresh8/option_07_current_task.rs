struct Worker {
    current: Option<String>,
    done: Vec<String>,
}

impl Worker {
    fn start(&mut self, task: &str) {
        self.finish();
        self.current = Some(task.to_string());
    }

    fn finish(&mut self) {
        if let Some(task) = self.current.take() {
            self.done.push(task);
        }
    }
}

fn main() {
    let mut worker = Worker {
        current: None,
        done: Vec::new(),
    };
    worker.start("sweep");
    worker.start("mop");
    println!("current: {:?}", worker.current);
    worker.finish();
    println!("done: {}", worker.done.join(", "));
}
