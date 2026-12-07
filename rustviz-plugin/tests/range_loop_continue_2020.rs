// #2020 sibling: the `continue` path goes round holding s; the path that
// moves s breaks. Every pass starts with s owned.
fn moves_then_breaks(n: u32, c: bool) {
    let s = String::from("a");
    for _ in 0..n {
        if c {
            continue;
        }
        drop(s);
        break;
    }
}
fn main() {
    moves_then_breaks(3, false);
}
