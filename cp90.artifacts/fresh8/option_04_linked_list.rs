struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

struct List {
    head: Option<Box<Node>>,
}

impl List {
    fn push(&mut self, value: i32) {
        let old_head = self.head.take();
        let node = Node {
            value,
            next: old_head,
        };
        self.head = Some(Box::new(node));
    }

    fn pop(&mut self) -> Option<i32> {
        let node = self.head.take()?;
        self.head = node.next;
        Some(node.value)
    }
}

fn main() {
    let mut list = List { head: None };
    list.push(1);
    list.push(2);
    while let Some(value) = list.pop() {
        println!("{}", value);
    }
}
