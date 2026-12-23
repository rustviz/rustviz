struct TreeNode {
    left: Option<Box<TreeNode>>,
    right: Option<Box<TreeNode>>,
}

fn depth(node: &Option<Box<TreeNode>>) -> usize {
    match node {
        None => 0,
        Some(inner) => {
            let left = depth(&inner.left);
            let right = depth(&inner.right);
            if left > right { left + 1 } else { right + 1 }
        }
    }
}

fn main() {
    let leaf = TreeNode { left: None, right: None };
    let branch = TreeNode { left: Some(Box::new(leaf)), right: None };
    let other = TreeNode { left: None, right: None };
    let root = Some(Box::new(TreeNode {
        left: Some(Box::new(branch)),
        right: Some(Box::new(other)),
    }));
    println!("Depth: {}", depth(&root));
}
