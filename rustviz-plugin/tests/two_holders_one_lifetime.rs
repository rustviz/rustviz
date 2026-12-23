// Two parts of one value hold a loan each. Both have the same lifetime, so by
// its type each could hold either; each gives back only its own.
struct Pair<'a> {
    left: &'a String,
    right: &'a String,
}

fn main() {
    let x = String::from("x");
    let y = String::from("y");
    let t = Pair { left: &x, right: &y };
    println!("{} {}", t.left, t.right);
    let u = (&x, &y);
    println!("{} {}", u.0, u.1);
}
