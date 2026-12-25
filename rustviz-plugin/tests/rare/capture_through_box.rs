// The closure captures just the inside of the Box.
// "The value inside b can’t be moved out through the closure."
fn main() {
    let mut b = Box::new(String::new());
    let mut write = || {
        (*b).push('x');
    };
    write();
}
