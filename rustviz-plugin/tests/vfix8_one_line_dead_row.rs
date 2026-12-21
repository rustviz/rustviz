// vfix8: code that never runs on a row with no mark of its own (an
// `if false { … }` on one line, whose condition runs but whose block
// doesn't). The row's note still has a home: a stroke across the row,
// "At L<n>: …". `take(s)` after the `return` is unreachable and not
// borrow-checked, which is why `s` can still be printed after the block.
#![allow(unreachable_code)]
fn take(_s: String) {}

fn dead_block_with_return() {
    let s = String::from("a");
    if false { let r = &s; return; take(s); }
    println!("{s}");
}

fn dead_block() {
    let s = String::from("a");
    if false { let _r = &s; }
    println!("{s}");
    take(s);
}

fn main() {
    dead_block_with_return();
    dead_block();
}
