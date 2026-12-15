fn pick(c: bool) {
    let s = String::from("a");
    let t = String::from("b");
    let x = if c {
        Some(&s)
    } else {
        Some(&t)
    };
    assert_eq!(x.unwrap(), if c { &s } else { &t });
}
fn main() {
    pick(false);
    pick(true);
}
