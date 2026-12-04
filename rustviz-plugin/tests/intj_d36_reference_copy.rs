// D36: `x = y;` of a shared reference is a copy of y (MIR reborrows `*y`
// at the coercion site). A reborrow the student writes (`&*y`), and a
// shared reference made from a `&mut`, stay reborrows.
fn main() {
    let a = String::from("a");
    let y: &String = &a;
    let x: &String;
    x = y;
    let z = &*y;
    let mut b = String::from("b");
    let m = &mut b;
    let r: &String = m;
    println!("{} {} {} {}", x, y, z, r);
}
