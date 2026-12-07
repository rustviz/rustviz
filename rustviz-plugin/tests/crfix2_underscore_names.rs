// CR20 (crfix2): bindings the student names `_0` and `_1` are variables,
// not MIR temporaries. `_1: &String` (rustc accepts `let _: &String = _1;`),
// so `_1.len()` borrows what `_1` points to (`_0`), not `_1` itself.
fn main() {
    let _0 = String::from("a");
    let _1 = &_0;
    let _ = _1.len();
}
