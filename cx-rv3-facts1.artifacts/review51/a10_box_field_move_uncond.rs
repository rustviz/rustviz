struct P { a: String, b: String }
fn main() {
    let bx = Box::new(P { a: String::from("a"), b: String::from("b") });
    let x = bx.a;
    println!("{} {}", x, bx.b);
}
