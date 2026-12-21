// cx-rv3-intQ (D46.2): rv3_1955_04 with the early return's condition
// false, so the destructuring store into s5 runs: the store census must
// still require it to be stated (the control for `exempt:not_runtime`).
struct Pair {
    a: String,
    b: String,
}

fn main() {
    let s = String::from("hey");
    let s2 = String::from("hey");
    let p = Pair { a: s, b: s2 };
    if false { return; }
    let Pair { a: s5, .. } = p;
}
