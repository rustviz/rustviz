// Refused with either text: `r` is a `&mut` from the first or the second field.
fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    match (&mut a, &mut b, 1) {
        (r, _, 0) | (_, r, _) => r.push('c'),
    }
}
