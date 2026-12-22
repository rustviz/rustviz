#[derive(Default)]
struct Tree {
    root: Option<Box<Node>>,
}
struct Node {
    key: i32,
    left: Tree,
    right: Tree,
}
impl Tree {
    fn insert(&mut self, key: i32) -> bool {
        match &mut self.root {
            None => {
                let node = Node { key, left: Tree::default(), right: Tree::default() };
                self.root = Some(Box::new(node));
                true
            }
            Some(node) if key == node.key => false,
            Some(node) if key < node.key => node.left.insert(key),
            Some(node) => node.right.insert(key),
        }
    }
}
fn main() {
    let mut tree = Tree::default();
    for key in [5, 3, 8, 3] {
        let added = tree.insert(key);
        println!("{key}: {added}");
    }
}
