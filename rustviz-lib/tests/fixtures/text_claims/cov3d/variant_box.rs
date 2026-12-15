#[derive(Debug)]
enum Tree {
    Branch(Box<Tree>),
    Empty,
}
fn main() {
    let depth;
    {
        let tree = Tree::Branch(Box::new(Tree::Empty));
        depth = match &tree {
            Tree::Branch(next) => matches!(**next, Tree::Empty) as i32,
            Tree::Empty => 0,
        };
    }
    assert_eq!(depth, 1);
}
