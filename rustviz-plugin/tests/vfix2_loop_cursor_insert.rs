// NC3 sibling: the same insert with `loop` + `match` and an explicit cursor; the
// `Some(node)` arm's node goes out of scope at its end, slot keeps its reference.
struct Node {
    val: i32,
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

fn insert(root: &mut Option<Box<Node>>, val: i32) {
    let mut slot = root;
    loop {
        match slot {
            Some(node) => {
                slot = if val < node.val { &mut node.left } else { &mut node.right };
            }
            None => break,
        }
    }
    *slot = Some(Box::new(Node { val, left: None, right: None }));
}

fn main() {
    let mut root = None;
    insert(&mut root, 5);
    insert(&mut root, 3);
    println!("{}", root.unwrap().val);
}
