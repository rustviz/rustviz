fn pick(c: bool) -> usize {
    let s = String::from("a");
    let n = if c {
        drop(s);
        1
    } else {
        2
    };
    n
}
fn main() { pick(true); }
