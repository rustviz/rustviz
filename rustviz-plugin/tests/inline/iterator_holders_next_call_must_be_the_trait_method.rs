struct Spelled;
impl Spelled { fn next(&mut self) -> Option<String> { None } }
fn check(mut real: std::vec::IntoIter<String>, mut other: Spelled) {
    if let Some(a) = real.next() { drop(a); }
    if let Some(b) = other.next() { drop(b); }
    for c in real { drop(c); }
}
