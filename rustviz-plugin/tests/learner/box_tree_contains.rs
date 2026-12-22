struct Node {
    key: i32,
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}
impl Node {
    fn leaf(key: i32) -> Self {
        Node { key, left: None, right: None }
    }
    fn contains(&self, key: i32) -> bool {
        let mut node = self;
        loop {
            let next = if key == node.key {
                return true;
            } else if key < node.key {
                &node.left
            } else {
                &node.right
            };
            match next {
                Some(child) => node = child,
                None => return false,
            }
        }
    }
}
fn main() {
    let mut root = Node::leaf(5);
    root.left = Some(Box::new(Node::leaf(2)));
    println!("{} {}", root.contains(2), root.contains(9));
}
