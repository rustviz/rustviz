struct LeafTag(i32);
impl Drop for LeafTag {
    fn drop(&mut self) {}
}

enum BTree {
    Split { tag: LeafTag, left: Box<BTree>, right: Box<BTree> },
    Leaf(i32),
}

fn take_branch(tree: BTree, go_left: bool) -> Box<BTree> {
    match tree {
        BTree::Split { left, .. } if go_left => left,
        BTree::Split { right, .. } => right,
        BTree::Leaf(v) => Box::new(BTree::Leaf(v)),
    }
}
