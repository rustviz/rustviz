struct P { h: String, n: i32 }
fn main() {
    let mut p = P { h: String::from("a"), n: 1 };
    let mut q = String::from("q");
    (p.h, q) = (q, p.h);
    println!("{} {} {}", p.h, q, p.n);
}
