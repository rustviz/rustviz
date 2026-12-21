// shape: recursion: moving the next field out of a Box<Node>.
// Found by crtri (probes/src/p11c_rec_move_field.rs); class CR01.
struct Node { next: Option<Box<Node>> }
fn main() {
    let n = Box::new(Node { next: None });
    let m = n.next;
    drop(m);
}
