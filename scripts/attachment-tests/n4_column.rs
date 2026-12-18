struct P { a: String, b: String, n: u32 }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b"), n: 1 };
    let q = P { a: String::from("z"), ..p };
    println!("{} {} {}", q.a, q.b, q.n);
}
