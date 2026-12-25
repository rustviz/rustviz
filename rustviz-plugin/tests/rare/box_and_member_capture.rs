// A field beyond a dereference uses the field’s source name.
// "b.0 can’t be moved out through the closure." The other field
// stays usable outside the closure.
fn main() {
    let mut b = Box::new((String::new(), String::new()));
    let mut write = || {
        b.0.push('!');
    };
    b.1.push('x');
    write();
}
