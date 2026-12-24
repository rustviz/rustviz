// Moving one field leaves another field for the destructor.
// "p goes out of scope." Only p has a scope.
// On p.right's own last dot, "Its String is dropped here."
struct Pair { left: String, right: String }
fn main() {
    let p = Pair { left: String::new(), right: String::new() };
    drop(p.left);
    std::hint::black_box(&p.right);
}
