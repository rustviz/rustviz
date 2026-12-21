// CR30: `return S { a: s }` moves s into field a of the return value once.
// MIR stages s in a temporary first; that store is not a second move.
struct S { a: String }
fn f(c: bool) -> S {
    let s = String::from("x");
    if c {
        return S { a: s };
    }
    S { a: String::new() }
}
fn main() { let _ = f(true); }
