struct Node {
    val: i32,
    next: Option<Box<Node>>,
}
struct Stack {
    head: Option<Box<Node>>,
}
impl Stack {
    fn push(&mut self, val: i32) {
        let old = self.head.take();
        self.head = Some(Box::new(Node { val, next: old }));
    }
    fn pop(&mut self) -> Option<i32> {
        let node = self.head.take()?;
        self.head = node.next;
        Some(node.val)
    }
}
fn main() {
    let mut s = Stack { head: None };
    s.push(1);
    s.push(2);
    println!("{:?} {:?}", s.pop(), s.pop());
}
