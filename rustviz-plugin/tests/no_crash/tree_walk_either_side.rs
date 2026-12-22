// A search tree: each lap goes one of two ways down.
struct Tree { key: i32, left: Option<Box<Tree>>, right: Option<Box<Tree>> }

fn insert(root: &mut Option<Box<Tree>>, key: i32) {
    let mut cur = root;
    while let Some(node) = cur {
        cur = if key < node.key { &mut node.left } else { &mut node.right };
    }
    *cur = Some(Box::new(Tree { key, left: None, right: None }));
}
