enum Tree {
    Leaf,
    Node(Box<Tree>, i32, Box<Tree>),
}

fn leaf(value: i32) -> Box<Tree> {
    Box::new(Tree::Node(Box::new(Tree::Leaf), value, Box::new(Tree::Leaf)))
}

fn contains(tree: &Tree, wanted: i32) -> bool {
    match tree {
        Tree::Leaf => false,
        Tree::Node(_, value, _) if *value == wanted => true,
        Tree::Node(left, value, right) => {
            if wanted < *value {
                contains(left, wanted)
            } else {
                contains(right, wanted)
            }
        }
    }
}

fn main() {
    let left = leaf(2);
    let right = leaf(8);
    let tree = Tree::Node(left, 5, right);
    for number in [5, 8, 9] {
        println!("{} in tree: {}", number, contains(&tree, number));
    }
}
