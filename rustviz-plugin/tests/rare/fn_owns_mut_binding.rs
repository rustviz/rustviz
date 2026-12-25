// The capture is by value. A shared call lends the environment.
// "s can’t be moved out through the closure." s itself *is* mut.
fn main() {
    let mut s = String::new();
    s.push('a');
    let read = move || {
        s.len()
    };
    let _ = read();
    let _ = read();
}
