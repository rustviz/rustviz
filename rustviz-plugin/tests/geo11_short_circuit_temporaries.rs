// geo11 item 3 (C100 and its siblings): a temporary made in the first
// operand of `&&` / `||` is dropped at the end of that operand, on both
// edges out of its test (MIR: `drop(_n)` in the block each edge of the
// operand's `switchInt` enters), before the other operand or either branch
// runs. Its lane ends there; it never forks into the `if`'s branches.
fn label() -> String {
    String::from("l")
}
fn or_form(n: i32) {
    if label().is_empty() || n > 0 {
        println!("then");
    }
}
fn nested_in_while(mut n: i32) {
    while n > 0 {
        if label().len() > 0 && n > 2 {
            println!("big");
        }
        n -= 1;
    }
}
fn main() {
    or_form(1);
    nested_in_while(3);
}
