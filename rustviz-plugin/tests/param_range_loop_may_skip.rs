// crfix1 CR22 control: `0..n` may be empty, so the loop may not run at
// all and s is dropped through its drop flag only if it was not moved.
// #2020: on the loop's one pass s is owned until the move.
fn consume_once(n: u32) {
    let s = String::from("a");
    for _ in 0..n {
        drop(s);
        break;
    }
}
fn main() {
    consume_once(3);
}
