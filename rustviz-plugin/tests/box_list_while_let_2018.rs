// #2018 (crfix1 CR01): a Box-linked list walked with `while let` made
// Flow::value recurse without end (each lap asks for a place one
// projection longer, so the cycle key never repeated): stack overflow.
struct Node { val: String, next: Option<Box<Node>> }
fn main() {
    let list = Some(Box::new(Node { val: String::from("a"), next: None }));
    let mut cur = list;
    while let Some(n) = cur {
        println!("{}", n.val);
        cur = n.next;
    }
}
