// Borrowing a String mutably lets the body change the String.
// "s can’t be moved out through the closure." A Copy count can
// be passed by value while its binding is borrowed mutably.
fn main() {
    let mut s = String::new();
    let mut count = 0;
    let mut write = || {
        s.push('a');
        count += 1;
        count
    };
    let _ = write();
    let _ = (s, count);
}
