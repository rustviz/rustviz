enum Tree {
    Leaf(i32),
    Fork(Box<Tree>, Box<Tree>),
}
impl Tree {
    fn sum(&self) -> i32 {
        match self {
            Tree::Leaf(n) => *n,
            Tree::Fork(l, r) => l.sum() + r.sum(),
        }
    }
    fn flip(self) -> Tree {
        match self {
            Tree::Fork(l, r) => Tree::Fork(r, l),
            leaf => leaf,
        }
    }
}
fn main() {
    let small = Tree::Fork(Box::new(Tree::Leaf(1)), Box::new(Tree::Leaf(2)));
    let total = small.sum();
    let flipped = small.flip();
    if let Tree::Fork(left, _) = flipped {
        println!("{total} {}", left.sum());
    }
}
