// cx-rv3-ver13 s02 (NC3): a Book-style BST insert with a `while let` cursor. slot keeps
// the reference it takes at L13/L15 into the next pass and to the write at L18.
struct Node {
    val: i32,
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

fn insert(root: &mut Option<Box<Node>>, val: i32) {
    let mut slot = root;
    while let Some(node) = slot {
        if val < node.val {
            slot = &mut node.left;
        } else {
            slot = &mut node.right;
        }
    }
    *slot = Some(Box::new(Node { val, left: None, right: None }));
}

fn main() {
    let mut root = None;
    for v in [5, 3, 8] {
        insert(&mut root, v);
    }
    let top = root.unwrap();
    println!("{}", top.val);
}
