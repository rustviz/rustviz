// Even a literal true leaves a second input in the checked graph.
// Before the brace "v may have no value yet." Rustc refuses &v there.
// At the brace "If it still has its value, that is dropped here."
fn main() {
    let v: String;
    if true { v = String::from("tea"); }
}
