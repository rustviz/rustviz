struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

struct Stack {
    head: Option<Box<Node>>,
}

impl Stack {
    fn push(&mut self, value: i32) {
        let old_head = self.head.take();
        let node = Box::new(Node { value, next: old_head });
        self.head = Some(node);
    }

    fn pop(&mut self) -> Option<i32> {
        let node = self.head.take()?;
        self.head = node.next;
        Some(node.value)
    }
}

fn main() {
    let mut stack = Stack { head: None };
    stack.push(1);
    stack.push(2);
    let top = stack.pop();
    println!("Top was {:?}", top);
    while let Some(value) = stack.pop() {
        println!("Popped {}", value);
    }
}
