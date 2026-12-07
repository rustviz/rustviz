// CR26 (crfix2): the borrow `v.iter()` takes is held by the `Iter` it
// returns, which `map` and `sum` use on; the call `iter` has returned before
// `map` runs. (rustc: `let it = v.iter().map(..); v.push(..); it.sum()` is
// E0502: the iterator keeps v borrowed.)
fn main() {
    let v = vec![String::from("a"), String::from("b")];
    let total: usize = v
        .iter()
        .map(|s| s.len())
        .sum();
    let first = &v
        [0];
    println!("{} {}", total, first);
}
