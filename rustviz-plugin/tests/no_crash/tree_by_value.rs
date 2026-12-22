// A tree taken apart by value, with a stack of the parts still to visit.
enum Tree { Leaf(String), Fork(Box<Tree>, Box<Tree>) }

fn leaves(tree: Tree) -> Vec<String> {
    let mut stack = vec![tree];
    let mut out = Vec::new();
    while let Some(top) = stack.pop() {
        match top {
            Tree::Leaf(name) => out.push(name),
            Tree::Fork(left, right) => {
                stack.push(*right);
                stack.push(*left);
            }
        }
    }
    out
}
