// shape: recursion: a recursive struct with Option<Box<Node>>.
// Found by crtri (probes/src/p11a_rec_type.rs); class CR01.
struct Node { val: String, next: Option<Box<Node>> }
fn main() {
    let n = Node { val: String::from("a"), next: None };
    println!("{}", n.val);
}
