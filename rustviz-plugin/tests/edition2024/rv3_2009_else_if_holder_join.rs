fn main() {
    let s = String::from("abc");
    let b = Box::new(s);
    let mut r = &*b;
    let r2 = r;
    let mut r3 = r;
    if r3.is_empty() {
    } else if r2.is_empty() {
    } else {
        r3 = r2;
    }
}
