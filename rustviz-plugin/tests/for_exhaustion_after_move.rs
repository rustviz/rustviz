// With no iterations the original value survives until scope exit.
// After any pass the next test sees an empty slot.
fn whole(k: usize) {
    let mut s = String::from("a");
    for _ in 0..k {
        s = String::from("b");
        drop(s);
    }
    println!("end");
}

struct Pair { left: String, right: String }
fn field(k: usize) {
    let mut p = Pair { left: "a".into(), right: "b".into() };
    for _ in 0..k {
        p.left = String::from("c");
        drop(p.left);
    }
    println!("{}", p.right);
}

fn main() {
    whole(0);
    field(2);
}
