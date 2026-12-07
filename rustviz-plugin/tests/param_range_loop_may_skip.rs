// crfix1 CR22 control: `0..n` may be empty, so the loop may not run at
// all and s is dropped through its drop flag only if it was not moved.
// Known wrong (#2020, kept as the base draws it): s's line on L5-6, before
// the move, says "s may have been moved out, so it can't be used here".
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
