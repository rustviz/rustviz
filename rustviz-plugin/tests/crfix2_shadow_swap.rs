// CR11 (crfix2): under shadowing, a call mark names the binding by its
// column's label. `let (b, a) = (a, b);` moves the first `a` into `b₂` and
// the first `b` into `a₂`; `println!` then borrows `a₂` and `b₂`, never the
// moved-from `a` and `b` (rustc: using the first `a` after line 4 is E0382).
fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let (b, a) = (a, b);
    println!("{} {}", a, b);
}
