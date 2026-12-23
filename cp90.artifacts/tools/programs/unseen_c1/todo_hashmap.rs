use std::collections::HashMap;

struct TodoApp {
    tasks: HashMap<u32, String>,
    next_id: u32,
}

impl TodoApp {
    fn add(&mut self, text: &str) -> u32 {
        let id = self.next_id;
        self.tasks.insert(id, text.to_string());
        self.next_id += 1;
        id
    }

    fn finish(&mut self, id: u32) -> Option<String> {
        let text = self.tasks.remove(&id)?;
        println!("Done: {}", text);
        Some(text)
    }
}

fn main() {
    let mut app = TodoApp { tasks: HashMap::new(), next_id: 1 };
    let milk = app.add("Buy milk");
    let bread = app.add("Buy bread");
    let finished = app.finish(milk);
    if finished.is_none() {
        println!("Task {} does not exist", milk);
    }
    if let Some(text) = app.tasks.get(&bread) {
        println!("Still to do: {}", text);
    }
}
