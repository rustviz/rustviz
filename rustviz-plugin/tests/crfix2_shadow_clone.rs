// CR11 (crfix2): `s₂` (the shadowing `let s = s + "b"`) is what `clone`
// and `println!` borrow; the first `s` was moved into `s + "b"` at line 6.
// The receiver label and the formatting operand both name the column, s₂.
fn main() {
    let s = String::from("a");
    let s = s + "b";
    let x = 5; let x = x + 1;
    let t = s.clone(); let t = (t, x);
    println!("{} {:?}", s, t);
}
