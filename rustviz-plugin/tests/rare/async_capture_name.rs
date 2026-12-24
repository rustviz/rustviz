// A block owns the future. Its environment is not a closure.
fn main() {
    let arg = String::new();
    let fut = async { arg.len() };
    drop(fut);
    drop(arg);
}
