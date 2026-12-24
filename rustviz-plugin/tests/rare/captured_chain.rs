// Rustc captures both dereferences of the reference to a reference.
// "What f transitively points to" is the String inside the closure.
fn main() {
    let mut s = String::new();
    let mut r = &mut s;
    let f = &mut r;
    let mut write = || {
        (**f).push('a');
    };
    write();
}
