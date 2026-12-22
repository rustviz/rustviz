struct Node {
    name: String,
    parent: Option<Box<Node>>,
}
impl Node {
    fn grandparent(&self) -> Option<&String> {
        let parent = self.parent.as_ref()?;
        let grand = parent.parent.as_ref()?;
        Some(&grand.name)
    }
}
fn main() {
    let root = Node { name: String::from("root"), parent: None };
    let mid = Node { name: String::from("mid"), parent: Some(Box::new(root)) };
    println!("{:?} for {}", mid.grandparent(), mid.name);
}
