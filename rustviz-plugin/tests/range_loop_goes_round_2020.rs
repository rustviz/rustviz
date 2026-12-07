// #2020 sibling: the loop goes round while c is false; the only path that
// moves s breaks, so every pass starts with s owned.
fn moves_on_break(n: u32, c: bool) {
    let s = String::from("a");
    for _ in 0..n {
        if c {
            drop(s);
            break;
        }
    }
}
fn main() {
    moves_on_break(3, true);
}
