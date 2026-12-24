// The use of t.1 establishes its column. Only that part's drop is
// conditional. The other String is always dropped on its own dot.
fn run(flag: bool) {
    let t = (String::new(), String::new());
    std::hint::black_box(&t.0);
    if flag { drop(t.1); }
}
fn main() {}
