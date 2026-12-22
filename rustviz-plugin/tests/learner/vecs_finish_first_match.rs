#[derive(Debug, Clone)]
struct Task {
    title: String,
    done: bool,
}
struct Board {
    tasks: Vec<Task>,
}
impl Board {
    fn find(&self, title: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.title == title)
    }
    fn finish(&mut self, title: &str) {
        for task in &mut self.tasks {
            if task.title != title {
                continue;
            }
            task.done = true;
            break;
        }
    }
}
fn main() {
    let task = Task { title: String::from("wash"), done: false };
    let mut board = Board { tasks: vec![task.clone(), task] };
    board.finish("wash");
    let found = board.find("wash").cloned();
    board.tasks.clear();
    println!("{found:?}");
}
