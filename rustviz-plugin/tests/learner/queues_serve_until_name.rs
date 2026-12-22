use std::collections::VecDeque;

struct Desk {
    waiting: VecDeque<String>,
    served: Vec<String>,
}

impl Desk {
    fn serve_until(&mut self, last: &str) -> usize {
        while let Some(name) = self.waiting.pop_front() {
            let stop = name == last;
            self.served.push(name);
            if stop {
                break;
            }
        }
        self.waiting.len()
    }
}

fn main() {
    let mut desk = Desk { waiting: VecDeque::new(), served: Vec::new() };
    for name in ["Ana", "Ben", "Cleo"] {
        desk.waiting.push_back(name.to_string());
    }
    let left = desk.serve_until("Ben");
    println!("{left} left, served {:?}", desk.served);
}
