struct P { a: String, b: String }
fn main() {
    let mut p = P { a: String::from("a"), b: String::from("b") };
    let ra = &mut p.a;
    let rb = &p.b;
    ra.push_str(rb);
    let x = p.a;
    p.a = String::from("new");
    println!("{x} {}", p.a);
}
