// MIR value flow must keep successive same-name loop bindings separate.
// A user IntoIterator impl can yield unrelated data despite carrying the
// input's lifetime.
static OTHER: i32 = 99;
struct Other<'a>(&'a i32);
impl<'a> IntoIterator for Other<'a> {
    type Item = &'a i32;
    type IntoIter = std::array::IntoIter<&'a i32, 1>;
    fn into_iter(self) -> Self::IntoIter { [&OTHER].into_iter() }
}
// A generic field might not need dropping for the caller's concrete type.
fn generic<T>(xs: Vec<(i32, T)>) {
    for (k, _) in xs { std::hint::black_box(k); }
}
fn main() {
    let first = 1;
    let second = 2;
    let third = 3;
    for r in [&second, &third] {
        println!("{r}");
    }
    for r in [&first] {
        println!("{r}");
    }
    for unrelated in Other(&second) {
        println!("{unrelated}");
    }
}
