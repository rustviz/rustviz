fn f(a: bool, b: bool) {
    let s = String::from("a");
    'outer: loop {
        loop {
            if a {
                drop(s);
                break 'outer;
            }
            if b {
                break 'outer;
            }
        }
    }
}
fn main() { f(true, false); }
