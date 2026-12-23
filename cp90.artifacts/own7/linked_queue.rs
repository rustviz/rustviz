struct Item {
    value: String,
    next: Option<Box<Item>>,
}

struct Queue {
    head: Option<Box<Item>>,
    len: usize,
}

impl Queue {
    fn push(&mut self, value: String) {
        let mut spot = &mut self.head;
        while let Some(item) = spot {
            spot = &mut item.next;
        }
        *spot = Some(Box::new(Item { value, next: None }));
        self.len += 1;
    }

    fn pop(&mut self) -> Option<String> {
        let first = self.head.take()?;
        self.head = first.next;
        self.len -= 1;
        Some(first.value)
    }

    fn peek(&self) -> Option<&String> {
        self.head.as_ref().map(|item| &item.value)
    }
}

fn main() {
    let mut queue = Queue { head: None, len: 0 };
    queue.push(String::from("first"));
    let second = String::from("second");
    queue.push(second);
    if let Some(front) = queue.peek() {
        println!("front: {}", front);
    }
    while let Some(value) = queue.pop() {
        println!("{} ({} left)", value, queue.len);
    }
}
