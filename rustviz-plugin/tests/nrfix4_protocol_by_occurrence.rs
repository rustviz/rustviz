// nrfix4 (CR48): the student's own method named `deref` beside the
// implicit `Deref::deref` that `s.trim()` makes on a `String`, on one
// row. Two calls of one name are two call occurrences: w is passed to
// the student's deref, with no deref coercion.
struct Wrap {
    s: String,
}

impl Wrap {
    fn deref(&self) -> &String {
        &self.s
    }
}

fn main() {
    let w = Wrap { s: String::from("a") };
    let s = String::from("b");
    let n = w.deref().len() + s.trim().len();
    println!("{} {}", n, w.s);
}
