// shape: fields: impl Drop fields with a partial move and Pair { right, .. }.
// Found by ver13b (probes/fresh/f09_drop_partial_move.rs).
struct Noisy(&'static str);
impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}
struct Pair {
    left: Noisy,
    right: Noisy,
}
fn main() {
    let p = Pair { left: Noisy("l"), right: Noisy("r") };
    let l = p.left;
    println!("took {}", l.0);
    drop(l);
    let q = Pair { left: Noisy("ql"), right: Noisy("qr") };
    match q {
        Pair { right, .. } => println!("got {}", right.0),
    }
    println!("end");
}
