struct Node {
    value: i32,
    next: Option<Box<Node>>,
}
struct Stack {
    head: Option<Box<Node>>,
}
impl Stack {
    fn push(&mut self, value: i32) {
        let old = self.head.take();
        self.head = Some(Box::new(Node { value, next: old }));
    }
    fn pop(&mut self) -> Option<i32> {
        match self.head.take() {
            None => None,
            Some(node) => {
                self.head = node.next;
                Some(node.value)
            }
        }
    }
}
fn main() {
    let mut stack = Stack { head: None };
    stack.push(1);
    stack.push(2);
    while let Some(top) = stack.pop() {
        println!("{top}");
    }
}
