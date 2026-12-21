// crfix1 CR19: `Some(p)` is a temporary whose payload the pattern
// destructures; `a` takes p.a from it, `b: _` binds nothing, so p.b is
// dropped with the temporary.
struct Pair { a: String, b: String }
fn main() {
    let p = Pair { a: String::from("a"), b: String::from("b") };
    if let Some(Pair { a, b: _ }) = Some(p) {
        let _ = a.len();
    }
}
