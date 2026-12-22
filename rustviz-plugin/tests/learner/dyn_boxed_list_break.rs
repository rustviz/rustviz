trait Task {
    fn run(&self) -> bool;
}

struct Say(String);

impl Task for Say {
    fn run(&self) -> bool {
        println!("{}", self.0);
        !self.0.is_empty()
    }
}

fn main() {
    let tasks: Vec<Box<dyn Task>> = vec![Box::new(Say(String::from("go"))), Box::new(Say(String::new()))];
    for task in &tasks {
        if !task.run() {
            break;
        }
    }
    println!("{}", tasks.len());
}
