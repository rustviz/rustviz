// nrfix2 (CR48): `w.deref()` is the student's own method; `s.trim()` on
// the same row makes an implicit `Deref::deref` call. Which call is a
// protocol's is decided by its MIR location, not by row and name.
// (Known wrong, not pinned: w's dot also states `len receives a shared
// reference to the string slice returned by s.trim`, the other `len`
// call's transfer: a follow-up.)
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
