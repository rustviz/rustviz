// Skipping the right operand of && changes which loan reaches r.
// Both paths agree that "s is borrowed immutably by r."
fn main() {
    let s = String::new();
    let mut r = &s;
    let test = std::hint::black_box(false);
    if test && { r = &s; false } {}
    std::hint::black_box(r);
}
