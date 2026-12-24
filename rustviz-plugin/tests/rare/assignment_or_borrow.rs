// "This line assigns to v" is a write. "v is borrowed mutably"
// is a different event. An assignment to an element can cause both.
fn main() {
    let mut v = vec![1];
    v[0] = 2;
    v.push(3);
    let r = &mut v[1];
    *r += 1;
    v = vec![4];
    drop(v);
}
