// #2018 (crfix1 CR01): the same loop with no payload but the link.
struct Node { next: Option<Box<Node>> }
fn main() {
    let mut cur = Some(Box::new(Node { next: None }));
    while let Some(n) = cur {
        cur = n.next;
    }
}
