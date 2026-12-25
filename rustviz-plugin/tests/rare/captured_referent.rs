// Rustc captures *r. "What r points to" is the String, and the
// binding r is a mutable reference.
fn main() {
    let mut s = String::new();
    let r = &mut s;
    let mut edit = || {
        r.push('!');
    };
    edit();
}
