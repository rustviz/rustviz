// No use of the second part, so it has no column of its own.
// "t goes out of scope. Its Vec<i32> is dropped here."
fn main() {
    let t = (String::new(), vec![1]);
    drop(t.0);
}
