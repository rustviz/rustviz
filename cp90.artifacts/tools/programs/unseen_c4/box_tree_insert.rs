#[derive(Debug)]
struct Tree {
    value: i32,
    left: Option<Box<Tree>>,
    right: Option<Box<Tree>>,
}

impl Tree {
    fn new(value: i32) -> Tree {
        Tree { value, left: None, right: None }
    }

    fn insert(&mut self, value: i32) {
        let side = if value < self.value { &mut self.left } else { &mut self.right };
        match side {
            Some(child) => child.insert(value),
            None => *side = Some(Box::new(Tree::new(value))),
        }
    }
}

fn main() {
    let mut tree = Tree::new(50);
    for value in [30, 70, 40] {
        tree.insert(value);
    }
    println!("{:?}", tree);
}
