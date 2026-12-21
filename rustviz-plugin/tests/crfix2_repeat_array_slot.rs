// CR31 (crfix2): `arr[0] = &t` stores t's borrow in an element of arr;
// `arr[_]` isn't Rust, so it isn't named that way.
fn main() {
    let s = String::from("s");
    let t = String::from("t");
    let mut arr = [&s; 3];
    arr[0] = &t;
    let _ = (arr[0].len(), arr[1].len());
}
