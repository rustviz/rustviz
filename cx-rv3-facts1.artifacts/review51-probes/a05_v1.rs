struct P { h: String, n: i32 }
fn main() {
    let mut p = P { h: String::from("a"), n: 1 };
    let t = p.h;
    p.h = String::from("b");
    let _m = p;
    return;
    println!("{} {} {}", t, p.h, p.n);
}
