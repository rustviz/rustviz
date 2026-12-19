fn set(r: &mut String) {
    *r = String::from("new");
}
fn main() {
    let mut s = String::from("old");
    let r = &mut s;
    *r = String::from("x");
    set(&mut s);
    println!("{}", s);
}
