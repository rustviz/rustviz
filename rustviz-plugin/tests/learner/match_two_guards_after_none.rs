struct Node {
    key: i32,
}
fn place(root: &mut Option<Node>, key: i32) -> i32 {
    match root {
        None => {
            *root = Some(Node { key });
            0
        }
        Some(node) if key == node.key => 1,
        Some(node) if key < node.key => key + 2,
        Some(_) => key + 3,
    }
}
fn main() {
    println!("{}", place(&mut None, 4));
}
