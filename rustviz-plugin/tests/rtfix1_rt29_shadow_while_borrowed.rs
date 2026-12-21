fn main() {
    let label = String::from("first");
    let r = &label;
    let label = String::from("second");
    let r2 = &label;
    println!("old={}, new={}", r, r2);
    let mut label = label;
    label.push_str("!");
    let label = label.len();
    println!("len={}", label);
}
