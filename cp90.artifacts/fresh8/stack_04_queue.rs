use std::collections::VecDeque;

struct Queue {
    waiting: VecDeque<String>,
}

impl Queue {
    fn enqueue(&mut self, name: &str) {
        self.waiting.push_back(name.to_string());
    }

    fn dequeue(&mut self) -> Option<String> {
        self.waiting.pop_front()
    }
}

fn main() {
    let mut queue = Queue {
        waiting: VecDeque::new(),
    };
    queue.enqueue("Mia");
    queue.enqueue("Leo");

    let next = queue.dequeue();
    if let Some(name) = next {
        println!("now serving {}", name);
    } else {
        println!("nobody is waiting");
    }
    println!("still waiting: {}", queue.waiting.len());
}
