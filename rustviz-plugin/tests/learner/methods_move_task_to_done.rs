struct TodoList {
    open: Vec<String>,
    done: Vec<String>,
}

impl TodoList {
    fn finish(&mut self, title: &str) {
        match self.open.iter().position(|task| task == title) {
            Some(index) => {
                let task = self.open.remove(index);
                self.done.push(task);
            }
            None => println!("no task called {title}"),
        }
    }
}

fn main() {
    let mut list = TodoList { open: Vec::new(), done: Vec::new() };
    list.open.push(String::from("wash"));
    list.open.push(String::from("cook"));
    list.finish("wash");
    list.finish("sleep");
    println!("{:?} {:?}", list.open, list.done);
}
