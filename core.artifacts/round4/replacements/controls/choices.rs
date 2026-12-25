fn set(x: &mut String, y: &mut String, a: bool, s: String) {
    *(if a { x } else { y }) = s;
}
fn with_try(x: &mut Vec<String>, i: Option<usize>, s: Option<String>) -> Option<()> {
    x[i?] = s?;
    Some(())
}
fn paired(v: &mut Vec<String>, a: String, b: String) {
    (v[0], v[1]) = (a, b);
}
fn nested(v: &mut Vec<String>, i: &mut Vec<String>, a: String, b: String) {
    v[{ i[0] = b; 0 }] = a;
}
fn again(v: &mut Vec<String>, mut i: usize, a: String, b: String) {
    v[i] = a; i += 1; v[i] = b;
}
